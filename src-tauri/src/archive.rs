use super::{err, open, Db, Result};
use rusqlite::Connection;
use std::path::Path;

fn snapshot(db: &Connection, path: &Path) -> Result<()> {
    if path.exists() {
        return Err("请使用新的文件名，已有文件不会被覆盖".into());
    }
    db.execute("VACUUM INTO ?", [path.to_str().ok_or("路径无效")?])
        .map_err(err)?;
    Ok(())
}

// Attach read-only. Keep both the original library and existing target books intact.
fn merge(path: &Path, source: &Path) -> Result<String> {
    if !source.is_file() {
        return Err("未找到可导入的书架文件".into());
    }
    let mut url = tauri::Url::from_file_path(source).map_err(|_| "书架路径无效")?;
    url.set_query(Some("mode=ro"));
    let mut db = open(path)?;
    db.execute_batch("PRAGMA trusted_schema=OFF").map_err(err)?;
    db.execute("ATTACH DATABASE ? AS old", [url.as_str()])
        .map_err(err)?;
    let tx = db.transaction().map_err(err)?;
    let has = |name: &str| {
        tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM old.sqlite_schema WHERE type='table' AND name=?)",
            [name],
            |r| r.get::<_, bool>(0),
        )
        .map_err(err)
    };
    if !has("books")? || !has("parts")? {
        return Err("请选择墨页书架备份".into());
    }
    let check: String = tx
        .query_row("PRAGMA old.quick_check(1)", [], |r| r.get(0))
        .map_err(err)?;
    if check != "ok" {
        return Err("备份完整性检查失败".into());
    }
    tx.execute_batch("CREATE TEMP TABLE incoming (src INTEGER PRIMARY KEY, dest INTEGER UNIQUE);
    INSERT INTO incoming(src) SELECT b.id FROM old.books b WHERE NOT EXISTS(SELECT 1 FROM main.books a WHERE a.path=b.path);
    INSERT INTO main.books(path,title,encoding,idx,pos,updated)
      SELECT path,title,encoding,idx,pos,updated FROM old.books JOIN incoming ON id=src ORDER BY id;
    UPDATE incoming SET dest=(SELECT a.id FROM old.books b JOIN main.books a USING(path) WHERE b.id=src);
    INSERT INTO main.parts SELECT dest,n,label,body FROM old.parts JOIN incoming ON book=src;").map_err(err)?;
    let count: i64 = tx
        .query_row("SELECT count(*) FROM incoming", [], |r| r.get(0))
        .map_err(err)?;
    let total: i64 = tx
        .query_row("SELECT count(*) FROM old.books", [], |r| r.get(0))
        .map_err(err)?;
    for (table, cols) in [
        ("pictures", "num,data"),
        ("covers", "data"),
        ("documents", "bytes"),
        ("marks", "n,start,finish,quote,note"),
    ] {
        if has(table)? {
            tx.execute(&format!("INSERT INTO main.{table}(book,{cols}) SELECT dest,{cols} FROM old.{table} JOIN incoming ON book=src"),[]).map_err(err)?;
        }
    }
    if has("folders")? && has("membership")? {
        tx.execute_batch("INSERT OR IGNORE INTO main.folders(name) SELECT name FROM old.folders;
          INSERT INTO main.membership SELECT dest,f.id FROM old.membership m JOIN incoming ON m.book=src JOIN old.folders o ON o.id=m.folder JOIN main.folders f ON f.name=o.name;").map_err(err)?;
    }
    let bad: bool = tx
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM incoming i JOIN main.books b ON b.id=i.dest
    WHERE b.title IS NULL OR b.encoding IS NULL OR b.idx<0 OR b.pos NOT BETWEEN 0 AND 1
    OR NOT EXISTS(SELECT 1 FROM main.parts WHERE book=b.id AND n=b.idx)
    OR (b.encoding='PDF' AND NOT EXISTS(SELECT 1 FROM main.documents WHERE book=b.id)))",
            [],
            |r| r.get(0),
        )
        .map_err(err)?;
    if bad {
        return Err("备份缺少正文或阅读位置无效，已取消合并".into());
    }
    tx.commit().map_err(err)?;
    Ok(format!(
        "已新增 {count} 本，跳过 {} 本重复书籍，原有进度和标注未变",
        total - count
    ))
}

#[tauri::command]
pub async fn library_transfer(db: Db<'_>, action: String) -> Result<String> {
    let path = db.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let dialog = rfd::FileDialog::new().add_filter("墨页书架", &["db"]);
        match action.as_str() {
            "backup" => {
                let Some(file) = dialog.set_file_name("墨页书架.db").save_file() else {
                    return Ok(String::new());
                };
                snapshot(&open(&path)?, &file)?;
                Ok(format!("书架已备份到 {}", file.display()))
            }
            "restore" => {
                let Some(file) = dialog.pick_file() else {
                    return Ok(String::new());
                };
                merge(&path, &file)
            }
            "legacy" => merge(
                &path,
                &path
                    .parent()
                    .and_then(Path::parent)
                    .ok_or("未找到旧书架")?
                    .join("com.inkleaf.reader/library.db"),
            ),
            _ => Err("未知操作".into()),
        }
    })
    .await
    .map_err(err)?
}
#[test]
fn roundtrip() {
    let root = std::env::temp_dir().join(format!("墨页 #{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let dest = root.join("new.db");
    let src = root.join("备份.db");
    let old = super::initialize(Path::new(":memory:")).unwrap();
    old.execute_batch("DROP TABLE documents; INSERT INTO books VALUES(1,'A','A','EPUB',0,0.5,9),(2,'B','B','EPUB',0,0,2);
 INSERT INTO parts VALUES(1,0,'章','文'),(2,0,'章','文'); INSERT INTO marks VALUES(1,1,0,0,1,'文','注');
 INSERT INTO folders VALUES(1,'分类'); INSERT INTO membership VALUES(1,1); INSERT INTO pictures VALUES(1,0,x'01');").unwrap();
    snapshot(&old, &src).unwrap();
    assert!(snapshot(&old, &src).is_err());
    let db = super::initialize(&dest).unwrap();
    db.execute_batch("INSERT INTO books VALUES(1,'B','B','EPUB',0,0.9,3); INSERT INTO parts VALUES(1,0,'章','文');").unwrap();
    for _ in 0..2 {
        merge(&dest, &src).unwrap();
    }
    assert_eq!(
        db.query_row("SELECT count(*) FROM books", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        2
    );
    assert_eq!(
        db.query_row("SELECT sum(pos) FROM books", [], |r| r.get::<_, f64>(0))
            .unwrap(),
        1.4
    );
    assert_eq!(db.query_row("SELECT count(*) FROM marks JOIN membership USING(book) JOIN pictures USING(book) WHERE book=2",[],|r|r.get::<_,i64>(0)).unwrap(),1);
    drop(db);
    std::fs::remove_file(src).unwrap();
    std::fs::remove_file(dest).unwrap();
    std::fs::remove_dir(root).unwrap();
}
