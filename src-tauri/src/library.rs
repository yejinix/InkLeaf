use super::{err, open, Db, Result};
use rusqlite::{params, Connection};
use serde::Serialize;

pub fn initialize(c: &Connection) -> Result<()> {
    c.execute_batch("CREATE TABLE IF NOT EXISTS folders(id INTEGER PRIMARY KEY AUTOINCREMENT,name TEXT NOT NULL UNIQUE COLLATE NOCASE);
 CREATE TABLE IF NOT EXISTS membership(book INTEGER PRIMARY KEY REFERENCES books(id) ON DELETE CASCADE,folder INTEGER NOT NULL REFERENCES folders(id) ON DELETE CASCADE);
 CREATE TABLE IF NOT EXISTS marks(id INTEGER PRIMARY KEY AUTOINCREMENT,book INTEGER NOT NULL REFERENCES books(id) ON DELETE CASCADE,n INTEGER NOT NULL,start INTEGER NOT NULL,finish INTEGER NOT NULL,quote TEXT NOT NULL,note TEXT NOT NULL);
 CREATE INDEX IF NOT EXISTS marks_book ON marks(book,n,start);").map_err(err)
}
#[derive(Serialize)]
pub struct Folder {
    id: i64,
    name: String,
    books: Vec<i64>,
}
#[tauri::command]
pub fn folders(db: Db) -> Result<Vec<Folder>> {
    let c = open(&db)?;
    let mut q=c.prepare("SELECT f.id,f.name,m.book FROM folders f LEFT JOIN membership m ON f.id=m.folder ORDER BY f.id").map_err(err)?;
    let mut rows = q.query([]).map_err(err)?;
    let mut list = Vec::<Folder>::new();
    while let Some(r) = rows.next().map_err(err)? {
        let id = r.get(0).map_err(err)?;
        if list.last().map(|f| f.id) != Some(id) {
            list.push(Folder {
                id,
                name: r.get(1).map_err(err)?,
                books: vec![],
            })
        }
        if let Some(b) = r.get::<_, Option<i64>>(2).map_err(err)? {
            list.last_mut().unwrap().books.push(b)
        }
    }
    Ok(list)
}
#[tauri::command]
pub fn folder_edit(db: Db, id: i64, name: String) -> Result<()> {
    let c = open(&db)?;
    let name = name.trim();
    if id > 0 && name.is_empty() {
        c.execute("DELETE FROM folders WHERE id=?", [id])
            .map_err(err)?;
        return Ok(());
    }
    if name.is_empty() || name.chars().count() > 32 {
        return Err("分类名需为 1 到 32 个字符".into());
    }
    let result = if id == 0 {
        c.execute("INSERT INTO folders(name) VALUES(?)", [name])
    } else {
        c.execute("UPDATE folders SET name=? WHERE id=?", params![name, id])
    };
    result.map_err(|e| {
        if e.sqlite_error_code() == Some(rusqlite::ErrorCode::ConstraintViolation) {
            "已有同名分类".into()
        } else {
            err(e)
        }
    })?;
    Ok(())
}
#[tauri::command]
pub fn assign(db: Db, book: i64, folder: i64) -> Result<()> {
    let c = open(&db)?;
    if folder == 0 {
        c.execute("DELETE FROM membership WHERE book=?", [book])
    } else {
        c.execute(
            "INSERT OR REPLACE INTO membership VALUES(?,?)",
            params![book, folder],
        )
    }
    .map_err(err)?;
    Ok(())
}
#[derive(Serialize)]
pub struct Mark {
    id: i64,
    n: usize,
    start: usize,
    finish: usize,
    quote: String,
    note: String,
}
#[tauri::command]
pub fn marks(db: Db, book: i64) -> Result<Vec<Mark>> {
    let c = open(&db)?;
    let mut q = c
        .prepare("SELECT id,n,start,finish,quote,note FROM marks WHERE book=? ORDER BY n,start,id")
        .map_err(err)?;
    let rows = q
        .query_map([book], |r| {
            Ok(Mark {
                id: r.get(0)?,
                n: r.get(1)?,
                start: r.get(2)?,
                finish: r.get(3)?,
                quote: r.get(4)?,
                note: r.get(5)?,
            })
        })
        .map_err(err)?;
    rows.collect::<rusqlite::Result<_>>().map_err(err)
}
#[tauri::command]
pub fn put_mark(
    db: Db,
    book: i64,
    id: i64,
    n: usize,
    start: usize,
    finish: usize,
    quote: String,
    note: String,
) -> Result<()> {
    let c = open(&db)?;
    if id > 0 {
        c.execute(
            "UPDATE marks SET note=? WHERE id=? AND book=?",
            params![note, id, book],
        )
    } else {
        c.execute(
            "INSERT INTO marks(book,n,start,finish,quote,note) VALUES(?,?,?,?,?,?)",
            params![book, n, start, finish, quote, note],
        )
    }
    .map_err(err)?;
    Ok(())
}
#[tauri::command]
pub fn delete_mark(db: Db, book: i64, id: i64) -> Result<()> {
    open(&db)?
        .execute("DELETE FROM marks WHERE book=? AND id=?", params![book, id])
        .map_err(err)?;
    Ok(())
}
#[derive(Serialize)]
pub struct Hit {
    n: usize,
    preview: String,
    count: usize,
}
fn scan(c: &Connection, term: &str, book: i64) -> Result<Vec<Hit>> {
    let term = term.trim();
    if term.is_empty() || term.chars().count() > 100 {
        return Err("请输入 1 到 100 个字符".into());
    }
    let re = regex::RegexBuilder::new(&regex::escape(term))
        .case_insensitive(true)
        .build()
        .map_err(err)?;
    let mut q = c
        .prepare("SELECT n,body FROM parts WHERE book=? AND body IS NOT NULL ORDER BY n")
        .map_err(err)?;
    let mut rows = q.query([book]).map_err(err)?;
    let mut hits = vec![];
    while let Some(row) = rows.next().map_err(err)? {
        let body = row.get_ref(1).map_err(err)?.as_str().map_err(err)?;
        let stripped;
        let body = if body.contains('\u{e030}') {
            static NOTE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
            stripped = NOTE
                .get_or_init(|| {
                    regex::Regex::new(r"\x{e030}[^\x{e031}\n]*\x{e031}|\x{e032}").unwrap()
                })
                .replace_all(body, "");
            stripped.as_ref()
        } else {
            body
        };
        let plain;
        let body = if body.contains(|c: char| ('\u{e001}'..='\u{e02f}').contains(&c)) {
            plain = body
                .replace('\u{e009}', " ")
                .replace(|c: char| ('\u{e001}'..='\u{e02f}').contains(&c), "");
            plain.as_str()
        } else {
            body
        };
        let mut count = 0;
        let mut preview = String::new();
        for line in body.lines().filter(|l| !l.starts_with("\u{e000}img:")) {
            let mut matches = re.find_iter(line);
            if let Some(m) = matches.next() {
                if count == 0 {
                    let from = line[..m.start()]
                        .char_indices()
                        .rev()
                        .nth(16)
                        .map_or(0, |(i, _)| i);
                    let to = m.end()
                        + line[m.end()..]
                            .char_indices()
                            .nth(28)
                            .map_or(line.len() - m.end(), |(i, _)| i);
                    preview = line[from..to].to_owned();
                }
                count += 1 + matches.count()
            }
        }
        if count > 0 {
            hits.push(Hit {
                n: row.get(0).map_err(err)?,
                preview,
                count,
            })
        }
    }
    Ok(hits)
}
#[tauri::command]
pub async fn search_text(db: Db<'_>, book: i64, term: String) -> Result<Vec<Hit>> {
    let path = db.inner().clone();
    tauri::async_runtime::spawn_blocking(move || scan(&open(&path)?, &term, book))
        .await
        .map_err(err)?
}
#[test]
fn library_features() {
    let c = super::initialize(std::path::Path::new(":memory:")).unwrap();
    c.execute_batch("INSERT INTO books(id,title) VALUES(1,'测试'); INSERT INTO folders VALUES(1,'小说'); INSERT INTO membership VALUES(1,1); INSERT INTO marks VALUES(1,1,0,1,4,'文字','笔记'); DELETE FROM folders;").unwrap();
    c.execute(
        "INSERT INTO parts VALUES(1,0,'开篇',?)",
        ["雪山[甲]雪山\n天\u{e010}地\u{e011}玄\u{e030}注解\u{e031}[1]\u{e032}\n\u{e000}img:2\nA.b a.b"],
    )
    .unwrap();
    assert_eq!(scan(&c, "天地玄", 1).unwrap()[0].count, 1);
    assert!(scan(&c, "注解", 1).unwrap().is_empty());
    assert_eq!(scan(&c, "雪山", 1).unwrap()[0].count, 2);
    assert_eq!(scan(&c, "A.b", 1).unwrap()[0].count, 2);
    assert!(scan(&c, "img", 1).unwrap().is_empty());
    assert_eq!(
        c.query_row("SELECT count(*) FROM membership", [], |r| r
            .get::<_, i64>(0))
            .unwrap(),
        0
    );
    assert_eq!(
        c.query_row("SELECT count(*) FROM marks", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        1
    );
    c.execute("DELETE FROM books", []).unwrap();
    assert_eq!(
        c.query_row("SELECT count(*) FROM marks", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        0
    );
}
