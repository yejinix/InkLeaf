#![windows_subsystem = "windows"]
use rusqlite::{params, Connection};
use serde::Serialize;
use std::{
    fs,
    path::{Path, PathBuf},
};
use tauri::Manager;
type Result<T> = std::result::Result<T, String>;
fn err(e: impl ToString) -> String {
    e.to_string()
}
fn open(path: &Path) -> Result<Connection> {
    let db = Connection::open(path).map_err(err)?;
    db.execute_batch("PRAGMA foreign_keys=ON;").map_err(err)?;
    Ok(db)
}
fn initialize(path: &Path) -> Result<Connection> {
    let db = open(path)?;
    db.execute_batch("CREATE TABLE IF NOT EXISTS books(id INTEGER PRIMARY KEY AUTOINCREMENT,path TEXT UNIQUE,title TEXT,encoding TEXT,idx INTEGER DEFAULT 0,pos REAL DEFAULT 0,updated INTEGER DEFAULT 0);
 CREATE TABLE IF NOT EXISTS parts(book INTEGER REFERENCES books(id) ON DELETE CASCADE,n INTEGER,label TEXT,body TEXT,PRIMARY KEY(book,n)); CREATE TABLE IF NOT EXISTS pictures(book INTEGER REFERENCES books(id) ON DELETE CASCADE,num INTEGER,data BLOB NOT NULL,PRIMARY KEY(book,num)); CREATE TABLE IF NOT EXISTS covers(book INTEGER PRIMARY KEY REFERENCES books(id) ON DELETE CASCADE,data BLOB NOT NULL);").map_err(err)?;
    db.execute_batch("CREATE TABLE IF NOT EXISTS documents(book INTEGER PRIMARY KEY REFERENCES books(id) ON DELETE CASCADE,bytes BLOB NOT NULL);").map_err(err)?;
    library::initialize(&db)?;
    Ok(db)
}
mod archive;
mod library;

#[derive(Default)]
struct BookBuffer(std::sync::Mutex<Vec<u8>>);

// Keep just one native input buffer. The WebView only holds the current slice.
#[tauri::command]
async fn book_chunk(
    buffer: tauri::State<'_, BookBuffer>,
    request: tauri::ipc::Request<'_>,
) -> Result<()> {
    let tauri::ipc::InvokeBody::Raw(data) = request.body() else {
        return Err("缺少文件分块".into());
    };
    let mut bytes = buffer.0.lock().map_err(err)?;
    let offset = request
        .headers()
        .get("x-offset")
        .and_then(|v| v.to_str().ok()?.parse::<usize>().ok())
        .ok_or("缺少分块位置")?;
    if offset == 0 {
        let size = request
            .headers()
            .get("x-length")
            .and_then(|v| v.to_str().ok()?.parse::<usize>().ok())
            .ok_or("缺少文件大小")?;
        *bytes = Vec::new();
        bytes.try_reserve_exact(size).map_err(err)?;
    }
    if bytes.len() != offset
        || data.len() > 1024 * 1024
        || data.len() > bytes.capacity() - bytes.len()
    {
        return Err("分块数据不连续".into());
    }
    bytes.extend_from_slice(data);
    Ok(())
}
#[tauri::command]
async fn finish_book(
    db: Db<'_>,
    buffer: tauri::State<'_, BookBuffer>,
    name: String,
    size: usize,
) -> Result<()> {
    let bytes = std::mem::take(&mut *buffer.0.lock().map_err(err)?);
    if size == 0 {
        return Ok(());
    }
    if bytes.len() != size
        || !Path::new(&name)
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("epub") || e.eq_ignore_ascii_case("txt"))
    {
        return Err("书籍数据不完整".into());
    }
    let path = db.inner().clone();
    tauri::async_runtime::spawn_blocking(move || add(&mut open(&path)?, Path::new(&name), &bytes))
        .await
        .map_err(err)?
}

mod pdf;
fn decode(bytes: &[u8]) -> Result<(String, String)> {
    let (enc, skip) = encoding_rs::Encoding::for_bom(bytes).unwrap_or_else(|| {
        if std::str::from_utf8(bytes).is_ok() {
            return (encoding_rs::UTF_8, 0);
        }
        let mut d = chardetng::EncodingDetector::new();
        d.feed(bytes, true);
        (d.guess(Some(b"cn"), true), 0)
    });
    let (s, bad) = enc.decode_without_bom_handling(&bytes[skip..]);
    if bad || s.contains('\0') || s.trim().is_empty() {
        return Err("文件为空或编码无法识别".into());
    }
    Ok((s.into_owned(), enc.name().into()))
}
fn split(s: &str) -> Vec<(String, &str)> {
    let re=regex::Regex::new(r"(?i)^(第[零〇一二三四五六七八九十百千万两\d]+[章回节卷部篇]|卷[一二三四五六七八九十\d]+|chapter\s+\d+|序章|前言|楔子|尾声|后记|番外|\d+[.、]\s*)").unwrap();
    let mut out = vec![];
    let mut start = 0;
    let mut offset = 0;
    let mut label = "正文".to_string();
    for line in s.split_inclusive('\n') {
        let t = line.trim();
        let head = t.len() <= 150 && re.is_match(t);
        if head || offset - start >= 60000 {
            if !s[start..offset].trim().is_empty() {
                out.push((label.clone(), &s[start..offset]));
            }
            start = offset;
            label = if head {
                t.into()
            } else {
                format!("正文 · {}", out.len() + 1)
            };
        }
        offset += line.len();
        while offset - start > 90000 {
            let mut end = start + 60000;
            while !s.is_char_boundary(end) {
                end -= 1
            }
            out.push((label.clone(), &s[start..end]));
            start = end;
            label = format!("正文 · {}", out.len() + 1);
        }
    }
    if !s[start..].trim().is_empty() {
        out.push((label, &s[start..]))
    }
    out
}
mod epub;
fn add(db: &mut Connection, path: &Path, bytes: &[u8]) -> Result<()> {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    bytes.hash(&mut h);
    let key = format!("file:{}:{}", path.display(), h.finish());
    let ext = path
        .extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_uppercase();
    let is_epub = matches!(ext.as_str(), "EPUB" | "FB2" | "MOBI" | "AZW3");
    let mut images = vec![];

    let mut encoding = ext.clone();
    let mut text = String::new();
    let pages = if is_epub {
        epub::illustrated(bytes, &mut images)?
    } else {
        let decoded = decode(bytes)?;
        text = decoded.0;
        if ext != "RTF" {
            encoding = decoded.1;
        }
        vec![]
    };
    let chunks = if pages.is_empty() {
        split(&text)
    } else {
        pages
            .iter()
            .map(|(title, body)| (title.clone(), body.as_str()))
            .collect()
    };
    let title = path.file_stem().unwrap_or_default().to_string_lossy();
    let artwork = if is_epub { epub::cover(bytes) } else { None };
    let tx = db.transaction().map_err(err)?;
    if tx
        .execute(
            "INSERT OR IGNORE INTO books(path,title,encoding) VALUES(?,?,?)",
            params![key, title, encoding],
        )
        .map_err(err)?
        == 0
    {
        if !images.is_empty() {
            let id: i64 = tx
                .query_row("SELECT id FROM books WHERE path=?", [&key], |r| r.get(0))
                .map_err(err)?;
            let missing: bool = tx
                .query_row(
                    "SELECT NOT EXISTS(SELECT 1 FROM pictures WHERE book=?)",
                    [id],
                    |r| r.get(0),
                )
                .map_err(err)?;
            let count: usize = tx
                .query_row("SELECT count(*) FROM parts WHERE book=?", [id], |r| {
                    r.get(0)
                })
                .map_err(err)?;
            if missing && count == chunks.len() {
                for (n, (name, body)) in chunks.iter().enumerate() {
                    if body.contains('\u{e000}')
                        && tx
                            .execute(
                                "UPDATE parts SET body=? WHERE book=? AND n=? AND label=?",
                                params![body, id, n, name],
                            )
                            .map_err(err)?
                            != 1
                    {
                        return Err("章节不匹配，原书已保留".into());
                    }
                }
                store_images(&tx, id, &images)?;
                tx.commit().map_err(err)?;
                return Err("已补齐插图，原有进度已保留".into());
            }
        }
        if let Some(data) = artwork {
            let added = tx
                .execute(
                    "INSERT OR IGNORE INTO covers SELECT id,? FROM books WHERE path=?",
                    params![data, key],
                )
                .map_err(err)?;
            tx.commit().map_err(err)?;
            if added > 0 {
                return Err("已为书架中的书补上封面".into());
            }
        }
        return Err("已在书架中".into());
    }
    let id = tx.last_insert_rowid();
    store_images(&tx, id, &images)?;
    if let Some(data) = artwork {
        tx.execute("INSERT INTO covers VALUES(?,?)", params![id, data])
            .map_err(err)?;
    }
    {
        let mut insert = tx
            .prepare("INSERT INTO parts VALUES(?,?,?,?)")
            .map_err(err)?;
        for (i, (name, body)) in chunks.into_iter().enumerate() {
            insert.execute(params![id, i, name, body]).map_err(err)?;
        }
    }
    tx.commit().map_err(err)
}
fn store_images(db: &Connection, id: i64, images: &[Vec<u8>]) -> Result<()> {
    for (i, data) in images.iter().enumerate() {
        db.execute("INSERT INTO pictures VALUES(?,?,?)", params![id, i, data])
            .map_err(err)?;
    }
    Ok(())
}
#[tauri::command]
fn picture(db: Db, id: i64, num: usize) -> Result<tauri::ipc::Response> {
    let data: Vec<u8> = open(&db)?
        .query_row(
            "SELECT data FROM pictures WHERE book=? AND num=?",
            params![id, num],
            |r| r.get(0),
        )
        .map_err(err)?;
    Ok(tauri::ipc::Response::new(data))
}
type Db<'a> = tauri::State<'a, PathBuf>;
#[tauri::command]
async fn import_book(db: Db<'_>, request: tauri::ipc::Request<'_>) -> Result<()> {
    let header = request
        .headers()
        .get("x-book-name")
        .ok_or("缺少文件名")?
        .to_str()
        .map_err(err)?;
    let name = percent_encoding::percent_decode_str(header)
        .decode_utf8()
        .map_err(err)?;
    let path = Path::new(name.as_ref());
    if !path.extension().is_some_and(|e| {
        ["txt", "epub", "mobi", "azw3", "fb2", "rtf"]
            .iter()
            .any(|ext| e.eq_ignore_ascii_case(ext))
    }) {
        return Err("不支持此文件格式".into());
    }
    let tauri::ipc::InvokeBody::Raw(bytes) = request.body() else {
        return Err("未收到文件内容，请重新选择".into());
    };
    add(&mut open(&db)?, path, bytes)
}
#[tauri::command]
fn cover(db: Db, id: i64) -> Result<tauri::ipc::Response> {
    let bytes: Vec<u8> = open(&db)?
        .query_row("SELECT data FROM covers WHERE book=?", [id], |r| r.get(0))
        .map_err(err)?;
    Ok(tauri::ipc::Response::new(bytes))
}
#[tauri::command]
fn set_cover(db: Db, request: tauri::ipc::Request) -> Result<()> {
    let id = request
        .headers()
        .get("x-book-id")
        .and_then(|s| s.to_str().ok())
        .and_then(|s| s.parse::<i64>().ok())
        .ok_or("未选择书籍")?;
    let tauri::ipc::InvokeBody::Raw(data) = request.body() else {
        return Err("未收到图片".into());
    };
    if !epub::image(data) || data.len() > 12 * 1024 * 1024 {
        return Err("请选择 12 MB 内的 PNG、JPEG 或 WebP 图片".into());
    }
    open(&db)?
        .execute(
            "INSERT OR REPLACE INTO covers VALUES(?,?)",
            params![id, data],
        )
        .map_err(err)?;
    Ok(())
}
#[derive(Serialize)]
struct Book {
    id: i64,
    title: String,
    encoding: String,
    idx: usize,
    pos: f64,
    count: usize,
    updated: i64,
    has_cover: bool,
}
#[tauri::command]
fn books(db: Db) -> Result<Vec<Book>> {
    let c = open(&db)?;
    let mut q=c.prepare("SELECT id,title,encoding,idx,pos,(SELECT count(*) FROM parts WHERE book=id),updated,EXISTS(SELECT 1 FROM covers WHERE book=books.id) FROM books ORDER BY updated DESC,id DESC").map_err(err)?;
    let rows = q
        .query_map([], |r| {
            Ok(Book {
                id: r.get(0)?,
                title: r.get(1)?,
                encoding: r.get(2)?,
                idx: r.get(3)?,
                pos: r.get(4)?,
                count: r.get(5)?,
                updated: r.get(6)?,
                has_cover: r.get(7)?,
            })
        })
        .map_err(err)?;
    rows.collect::<rusqlite::Result<_>>().map_err(err)
}
#[tauri::command]
fn toc(db: Db, id: i64) -> Result<Vec<String>> {
    let c = open(&db)?;
    let mut q = c
        .prepare("SELECT label FROM parts WHERE book=? ORDER BY n")
        .map_err(err)?;
    let rows = q.query_map([id], |r| r.get(0)).map_err(err)?;
    rows.collect::<rusqlite::Result<_>>().map_err(err)
}
#[tauri::command]
fn part(db: Db, id: i64, n: usize) -> Result<String> {
    open(&db)?
        .query_row(
            "SELECT coalesce(body,'') FROM parts WHERE book=? AND n=?",
            params![id, n],
            |r| r.get(0),
        )
        .map_err(err)
}
#[tauri::command]
fn save(db: Db, id: i64, n: usize, pos: f64) -> Result<()> {
    open(&db)?
        .execute(
            "UPDATE books SET idx=?,pos=?,updated=(SELECT max(updated)+1 FROM books) WHERE id=?",
            params![n, pos, id],
        )
        .map_err(err)?;
    Ok(())
}
#[tauri::command]
fn remove(db: Db, id: i64) -> Result<()> {
    open(&db)?
        .execute("DELETE FROM books WHERE id=?", [id])
        .map_err(err)?;
    Ok(())
}
fn main() {
    tauri::Builder::default()
        .manage(BookBuffer::default())
        .manage(pdf::Stage::default())
        .setup(|app| {
            let dir = app.path().app_data_dir()?;
            fs::create_dir_all(&dir)?;
            let path = dir.join("library.db");
            initialize(&path).map_err(std::io::Error::other)?;
            app.manage(path);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            library::search_text,
            library::folders,
            library::folder_edit,
            library::assign,
            library::marks,
            library::put_mark,
            library::delete_mark,
            books,
            import_book,
            book_chunk,
            finish_book,
            archive::library_transfer,
            pdf::pdf_begin,
            pdf::pdf_chunk,
            pdf::pdf_finish,
            pdf::pdf_size,
            pdf::pdf_range,
            pdf::pdf_pending,
            pdf::pdf_index,
            cover,
            set_cover,
            picture,
            toc,
            part,
            save,
            remove
        ])
        .run(tauri::generate_context!())
        .expect("InkLeaf");
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn chinese() {
        let s = "第一章 风起\n山雨欲来风满楼。\n第二章 月明\n长夜漫漫。";
        let bytes = encoding_rs::GBK.encode(s).0;
        assert_eq!(decode(&bytes).unwrap().0, s);
        assert_eq!(split(s).len(), 2);
    }
    #[test]
    fn huge() {
        let s = "山".repeat(200000);
        let v = split(&s);
        assert!(v.len() > 5);
        assert_eq!(v.iter().map(|x| x.1).collect::<String>(), s);
    }
    #[test]
    fn library() {
        let mut db = initialize(Path::new(":memory:")).unwrap();
        let p = Path::new("Cargo.toml");
        add(&mut db, p, b"abc").unwrap();
        assert!(add(&mut db, p, b"abc").is_err());
        db.execute("DELETE FROM books", []).unwrap();
        assert_eq!(
            db.query_row("SELECT count(*) FROM parts", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            0
        );
    }
}
