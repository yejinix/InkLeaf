use super::{err, open, Db, Result};
use rusqlite::{params, Connection};
use std::{collections::hash_map::DefaultHasher, hash::Hasher, io::Write, sync::Mutex};

const LIMIT: usize = 512 * 1024 * 1024;
const CHUNK: usize = 1024 * 1024;
struct Upload {
    tmp: Connection,
    size: usize,
    offset: usize,
    hash: DefaultHasher,
}
impl Upload {
    fn new(size: usize) -> Result<Self> {
        if !(1..=LIMIT).contains(&size) {
            return Err("PDF 大小须在 512 MB 以内".into());
        }
        // Empty filename creates a private, disk-backed database deleted on close.
        let tmp = Connection::open("").map_err(err)?;
        tmp.execute_batch("PRAGMA journal_mode=OFF; CREATE TABLE staging(data BLOB)")
            .map_err(err)?;
        tmp.execute("INSERT INTO staging VALUES(zeroblob(?))", [size])
            .map_err(err)?;
        let mut hash = DefaultHasher::new();
        hash.write_usize(size);
        Ok(Self {
            tmp,
            size,
            offset: 0,
            hash,
        })
    }
    fn append(&mut self, data: &[u8]) -> Result<()> {
        if data.len() != CHUNK.min(self.size - self.offset) || data.is_empty() {
            return Err("PDF 分块长度错误".into());
        }
        let mut blob = self
            .tmp
            .blob_open("main", "staging", "data", 1, false)
            .map_err(err)?;
        blob.write_at(data, self.offset).map_err(err)?;
        self.offset += data.len();
        self.hash.write(data);
        Ok(())
    }
    fn save(self, db: &mut Connection, name: &str, pages: usize) -> Result<i64> {
        if self.offset != self.size || !(1..=100000).contains(&pages) {
            return Err("PDF 不完整或页数超限".into());
        }
        let key = format!("file:{name}:{}", self.hash.finish());
        let title = std::path::Path::new(name)
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy();
        let tx = db.transaction().map_err(err)?;
        // v0.1.0 hashed a ZIP with the search index. Compare raw bytes for those books.
        {
            let mut q=tx.prepare("SELECT book FROM documents JOIN books ON id=book WHERE title=? AND length(bytes)=?").map_err(err)?;
            let mut rows = q.query(params![title, self.size]).map_err(err)?;
            while let Some(row) = rows.next().map_err(err)? {
                let existing = tx
                    .blob_open("main", "documents", "bytes", row.get(0).map_err(err)?, true)
                    .map_err(err)?;
                let incoming = self
                    .tmp
                    .blob_open("main", "staging", "data", 1, true)
                    .map_err(err)?;
                let mut a = vec![0; CHUNK];
                let mut b = vec![0; CHUNK];
                let mut same = true;
                for i in (0..self.size).step_by(CHUNK) {
                    let len = CHUNK.min(self.size - i);
                    existing.read_at_exact(&mut a[..len], i).map_err(err)?;
                    incoming.read_at_exact(&mut b[..len], i).map_err(err)?;
                    if a[..len] != b[..len] {
                        same = false;
                        break;
                    }
                }
                if same {
                    return Err("已在书架中".into());
                }
            }
        }
        if tx
            .execute(
                "INSERT OR IGNORE INTO books(path,title,encoding) VALUES(?,?,'PDF')",
                params![key, title],
            )
            .map_err(err)?
            == 0
        {
            return Err("已在书架中".into());
        }
        let id = tx.last_insert_rowid();
        tx.execute(
            "INSERT INTO documents VALUES(?,zeroblob(?))",
            params![id, self.size],
        )
        .map_err(err)?;
        {
            let mut src = self
                .tmp
                .blob_open("main", "staging", "data", 1, true)
                .map_err(err)?;
            let mut dst = tx
                .blob_open("main", "documents", "bytes", id, false)
                .map_err(err)?;
            if std::io::copy(&mut src, &mut dst).map_err(err)? != self.size as u64 {
                return Err("PDF 写入不完整".into());
            }
            dst.flush().map_err(err)?;
            let mut insert = tx
                .prepare("INSERT INTO parts VALUES(?,?,?,NULL)")
                .map_err(err)?;
            for i in 0..pages {
                insert
                    .execute(params![id, i, format!("第 {} 页", i + 1)])
                    .map_err(err)?;
            }
        }
        tx.commit().map_err(err)?;
        Ok(id)
    }
}
#[derive(Default)]
pub struct Stage(Mutex<Option<Upload>>);
#[tauri::command]
pub async fn pdf_begin(stage: tauri::State<'_, Stage>, size: usize) -> Result<()> {
    *stage.0.lock().map_err(err)? = if size == 0 {
        None
    } else {
        Some(Upload::new(size)?)
    };
    Ok(())
}
#[tauri::command]
pub async fn pdf_chunk(
    stage: tauri::State<'_, Stage>,
    request: tauri::ipc::Request<'_>,
) -> Result<()> {
    let tauri::ipc::InvokeBody::Raw(data) = request.body() else {
        return Err("缺少 PDF 分块".into());
    };
    stage
        .0
        .lock()
        .map_err(err)?
        .as_mut()
        .ok_or("导入已中止")?
        .append(data)
}
#[tauri::command]
pub async fn pdf_finish(
    stage: tauri::State<'_, Stage>,
    db: Db<'_>,
    name: String,
    pages: usize,
) -> Result<i64> {
    let upload = stage.0.lock().map_err(err)?.take().ok_or("导入已中止")?;
    let path = db.inner().clone();
    tauri::async_runtime::spawn_blocking(move || upload.save(&mut open(&path)?, &name, pages))
        .await
        .map_err(err)?
}
#[tauri::command]
pub async fn pdf_size(db: Db<'_>, id: i64) -> Result<usize> {
    open(&db)?
        .query_row(
            "SELECT length(bytes) FROM documents WHERE book=?",
            [id],
            |r| r.get(0),
        )
        .map_err(err)
}
#[tauri::command]
pub async fn pdf_range(
    db: Db<'_>,
    id: i64,
    start: usize,
    end: usize,
) -> Result<tauri::ipc::Response> {
    if end <= start || end - start > CHUNK {
        return Err("PDF 读取区间错误".into());
    }
    let c = open(&db)?;
    let blob = c
        .blob_open("main", "documents", "bytes", id, true)
        .map_err(err)?;
    let mut data = vec![0; end - start];
    blob.read_at_exact(&mut data, start).map_err(err)?;
    Ok(tauri::ipc::Response::new(data))
}
#[tauri::command]
pub async fn pdf_pending(db: Db<'_>) -> Result<Vec<(i64, usize)>> {
    let c = open(&db)?;
    let mut q = c
        .prepare("SELECT p.book,min(p.n) FROM documents d JOIN parts p ON p.book=d.book WHERE p.body IS NULL GROUP BY p.book")
        .map_err(err)?;
    let rows = q
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .map_err(err)?;
    rows.collect::<rusqlite::Result<_>>().map_err(err)
}
#[tauri::command]
pub async fn pdf_index(db: Db<'_>, id: i64, start: usize, text: Vec<String>) -> Result<()> {
    let mut c = open(&db)?;
    let tx = c.transaction().map_err(err)?;
    for (n, s) in text.iter().enumerate() {
        if tx
            .execute(
                "UPDATE parts SET body=? WHERE book=? AND n=? AND body IS NULL",
                params![s, id, start + n],
            )
            .map_err(err)?
            == 0
        {
            return Err("索引已停止".into());
        }
    }
    tx.commit().map_err(err)
}
#[test]
fn stream() {
    let mut c = super::initialize(std::path::Path::new(":memory:")).unwrap();
    let mut u = Upload::new(CHUNK + 3).unwrap();
    assert!(u.append(b"abc").is_err());
    u.append(&vec![7; CHUNK]).unwrap();
    u.append(b"end").unwrap();
    let id = u.save(&mut c, "sample.pdf", 3).unwrap();
    assert_eq!(
        c.query_row(
            "SELECT substr(bytes,-3) FROM documents WHERE book=?",
            [id],
            |r| r.get::<_, Vec<u8>>(0)
        )
        .unwrap(),
        b"end"
    );
    assert_eq!(
        c.query_row("SELECT count(*) FROM parts WHERE body IS NULL", [], |r| {
            r.get::<_, usize>(0)
        })
        .unwrap(),
        3
    );
}
