use super::{err, Result};
#[path = "layout.rs"]
mod layout;
use roxmltree::Document;
use std::{collections::HashMap, io::Read};
// Skip the external document type only. Never load a DTD or enable entity declarations.
fn normalize(xml: &str) -> String {
    static DOCTYPE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    let pattern = DOCTYPE.get_or_init(|| regex::Regex::new(
        r#"(?s)\A((?:\s|<\?[^?]*\?>|<!--.*?-->)*?)<!DOCTYPE\s+[\w:.-]+(?:\s+(?:PUBLIC\s+(?:"[^"]*"|'[^']*')\s+|SYSTEM\s+)(?:"[^"]*"|'[^']*'))?\s*>"#
    ).unwrap());
    pattern
        .replace(xml.trim_start_matches('\u{feff}'), "$1")
        .replace("&nbsp;", " ")
        .replace("&emsp;", "　")
}

#[test]
fn external_doctype() {
    let xml = "<?xml version='1.0'?>\r\n<!DOCTYPE html PUBLIC \"-//W3C//DTD XHTML 1.1//EN\"\r\n \"http://www.w3.org/TR/xhtml11/DTD/xhtml11.dtd\"><html><body>正文</body></html>";
    assert!(Document::parse(&normalize(xml)).is_ok());
    assert!(Document::parse(&normalize(
        "<!DOCTYPE html [<!ENTITY x 'bad'>]><html>&x;</html>"
    ))
    .is_err());
}
#[test]
fn local_book() {
    if let Some(path) = std::env::var_os("INKLEAF_TEST_EPUB") {
        let pages = read(&std::fs::read(path).unwrap()).unwrap();
        println!(
            "Parsed {} sections, {} UTF8 bytes",
            pages.len(),
            pages.iter().map(|p| p.1.len()).sum::<usize>()
        );
        assert!(!pages.is_empty());
    }
}

#[cfg(test)]
fn read(bytes: &[u8]) -> Result<Vec<(String, String)>> {
    illustrated(bytes, &mut vec![])
}

fn resolve(base: &str, href: &str) -> Option<String> {
    let decoded = percent_encoding::percent_decode_str(href.split('#').next()?)
        .decode_utf8()
        .ok()?;
    if decoded.contains(':') {
        return None;
    }
    let mut parts = base.split('/').collect::<Vec<_>>();
    parts.pop();
    for p in decoded.split('/') {
        match p {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            _ => parts.push(p),
        }
    }
    Some(parts.join("/"))
}
pub fn illustrated(bytes: &[u8], images: &mut Vec<Vec<u8>>) -> Result<Vec<(String, String)>> {
    let mut media = zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(err)?;
    let mut backgrounds = HashMap::new();
    let mut sheets = HashMap::new();
    let css = regex::Regex::new(
        r#"(?is)body\.([\w-]+)\s*\{[^{}]*?background(?:-image)?\s*:[^{}]*?url\(\s*['"]?([^)'"]+)"#,
    )
    .unwrap();
    let mut css_budget = 4 * 1024 * 1024;
    for name in media
        .file_names()
        .filter(|n| n.ends_with(".css"))
        .map(str::to_string)
        .collect::<Vec<_>>()
    {
        if css_budget == 0 {
            break;
        }
        let mut sheet = String::new();
        if let Ok(file) = media.by_name(&name) {
            let _ = file.take(css_budget).read_to_string(&mut sheet);
            css_budget -= sheet.len() as u64;
            sheets.insert(name.clone(), layout::rules(&sheet));
            for c in css.captures_iter(&sheet) {
                if let Some(path) = resolve(&name, c[2].trim()) {
                    backgrounds.insert(c[1].to_string(), path);
                }
            }
        }
    }
    let mut ids = HashMap::<String, usize>::new();
    let mut remaining = 192 * 1024 * 1024usize;
    let mut marker = |path: String, inline: Option<Vec<u8>>| -> Option<String> {
        let leaf = path.rsplit('/').next()?.to_ascii_lowercase();
        if leaf.starts_with("logo") || leaf == "chapter-head.png" {
            return None;
        }
        let id = if let Some(id) = ids.get(&path) {
            *id
        } else {
            let max = remaining.min(16 * 1024 * 1024);
            let data = if let Some(bytes) = inline {
                bytes
            } else {
                let f = media.by_name(&path).ok()?;
                if f.size() > max as u64 {
                    return None;
                }
                let mut data = Vec::new();
                f.take(max as u64 + 1).read_to_end(&mut data).ok()?;
                if image(&data) {
                    data
                } else {
                    layout::vector(std::str::from_utf8(&data).ok()?)?
                }
            };
            if data.len() > max {
                return None;
            }
            remaining -= data.len();
            let id = images.len();
            images.push(data);
            ids.insert(path, id);
            id
        };
        Some(format!("\n\u{e000}img:{id}\n"))
    };

    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(err)?;
    let mut budget = 128 * 1024 * 1024usize;
    let mut load = |name: &str| -> Result<String> {
        let f = zip.by_name(name).map_err(err)?;
        let limit = budget.min(16 * 1024 * 1024);
        let mut xml = String::new();
        f.take(limit as u64 + 1)
            .read_to_string(&mut xml)
            .map_err(err)?;
        if xml.len() > limit {
            return Err("EPUB 正文过大".into());
        }
        budget -= xml.len();
        Ok(normalize(&xml))
    };
    let container = load("META-INF/container.xml")?;
    let doc = Document::parse(&container).map_err(err)?;
    let root = doc
        .descendants()
        .find_map(|n| n.attribute("full-path"))
        .ok_or("缺少 EPUB 清单")?;
    let package = load(root)?;
    let manifest = Document::parse(&package).map_err(err)?;
    let mut files = HashMap::new();
    for item in manifest.descendants().filter(|n| n.has_tag_name("item")) {
        if let (Some(id), Some(href)) = (item.attribute("id"), item.attribute("href")) {
            files.insert(id, href);
        }
    }
    let mut nav = HashMap::new();
    for item in manifest.descendants().filter(|n| n.has_tag_name("item")) {
        if item
            .attribute("properties")
            .unwrap_or("")
            .split_whitespace()
            .any(|s| s == "nav")
            || item.attribute("media-type") == Some("application/x-dtbncx+xml")
        {
            if let Some(file) = item.attribute("href").and_then(|s| resolve(root, s)) {
                if let Ok(xml) = load(&file) {
                    nav.extend(layout::navigation(&file, &xml));
                }
            }
        }
    }
    let mut note_files = HashMap::new();
    let mut chapters = vec![];
    for item in manifest.descendants().filter(|n| n.has_tag_name("itemref")) {
        let Some(href) = item.attribute("idref").and_then(|id| files.get(id)) else {
            return Err("目录项缺失".into());
        };
        let href = percent_encoding::percent_decode_str(href.split('#').next().unwrap())
            .decode_utf8()
            .map_err(err)?;
        let mut parts = root.split('/').collect::<Vec<_>>();
        parts.pop();
        for p in href.split('/') {
            match p {
                "." | "" => {}
                ".." => {
                    parts.pop();
                }
                _ => parts.push(p),
            }
        }
        let filename = parts.join("/");
        let xml = load(&filename)?;
        let doc = Document::parse(&xml).map_err(|e| format!("{filename} · {e}"))?;
        if doc.root_element().has_tag_name("svg") {
            if let Some(img) = marker(filename.clone(), None) {
                chapters.push((
                    format!("插图 {}", chapters.len() + 1),
                    img.trim().to_owned(),
                ));
                continue;
            }
        }
        let Some(body) = doc
            .descendants()
            .find(|n| n.has_tag_name("body") || n.has_tag_name("svg"))
        else {
            continue;
        };
        let local = layout::rules(
            &doc.descendants()
                .filter(|n| n.has_tag_name("style"))
                .filter_map(|n| n.text())
                .collect::<Vec<_>>()
                .join("\n"),
        );
        let mut linked = doc
            .descendants()
            .filter(|n| n.has_tag_name("link"))
            .filter_map(|n| resolve(&filename, n.attribute("href")?))
            .filter_map(|p| sheets.get(&p))
            .take(24)
            .collect::<Vec<_>>();
        linked.push(&local);
        let notes = layout::notes(&doc);
        let mut text = String::new();
        // Private-use markers describe runs of text. Never execute markup supplied by a book.
        let mut stack = vec![(body, true)];
        while let Some((node, enter)) = stack.pop() {
            if enter
                && node.has_tag_name("svg")
                && !node.descendants().any(|n| n.has_tag_name("image"))
            {
                let fragment = &xml[node.range()];
                if let Some(data) = layout::vector(fragment) {
                    if let Some(img) =
                        marker(format!("{}#{}", filename, node.range().start), Some(data))
                    {
                        text.push_str(&img);
                        continue;
                    }
                }
            }
            if enter && node.is_element() {
                stack.push((node, false));
                stack.extend(node.children().rev().map(|n| (n, true)));
            }
            if node.ancestors().any(|p| {
                matches!(
                    p.tag_name().name(),
                    "script" | "style" | "rt" | "rp" | "iframe" | "object"
                )
            }) {
                continue;
            }
            let name = node.tag_name().name();
            if node.is_text() {
                if enter {
                    let raw = node.text().unwrap_or("");
                    if !raw.trim().is_empty() {
                        text.push_str(
                            &raw.replace(['\r', '\n'], " ")
                                .replace(|c: char| ('\u{e000}'..='\u{e03f}').contains(&c), ""),
                        );
                    } else if !raw.contains('\n') {
                        text.push(' ')
                    }
                }
                continue;
            }
            if matches!(name, "img" | "image") {
                if enter {
                    let src = node.attribute("src").or_else(|| {
                        node.attributes()
                            .find(|a| a.name() == "href")
                            .map(|a| a.value())
                    });
                    if let Some(mark) = src
                        .and_then(|v| resolve(&filename, v))
                        .and_then(|path| marker(path, None))
                    {
                        text.push_str(&mark)
                    }
                }
                continue;
            }
            if name == "a" {
                if let Some((file, id)) = node.attribute("href").and_then(|h| h.split_once('#')) {
                    let target = if file.is_empty() {
                        Some(filename.clone())
                    } else {
                        resolve(&filename, file)
                    };
                    if let Some(path) = target {
                        if path != filename
                            && !note_files.contains_key(&path)
                            && node.attributes().any(|a| {
                                matches!(a.name(), "type" | "class" | "role")
                                    && a.value().contains("note")
                            })
                        {
                            if let Ok(source) = load(&path) {
                                if let Ok(other) = Document::parse(&source) {
                                    note_files.insert(path.clone(), layout::notes(&other));
                                }
                            }
                        }
                        let lookup = if path == filename {
                            Some(&notes)
                        } else {
                            note_files.get(&path)
                        };
                        if let Some(note) = lookup.and_then(|m| m.get(id)) {
                            if enter {
                                text.push('\u{e030}');
                                text.push_str(note);
                                text.push('\u{e031}')
                            } else {
                                text.push('\u{e032}')
                            }
                        }
                    }
                }
            }
            if matches!(name, "td" | "th") {
                if enter && node.prev_sibling_element().is_some() {
                    text.push('\u{e009}')
                }
                if enter {
                    for (key, code) in [("colspan", '\u{e00a}'), ("rowspan", '\u{e00b}')] {
                        let span = node
                            .attribute(key)
                            .and_then(|s| s.parse::<usize>().ok())
                            .unwrap_or(1)
                            .min(32);
                        for _ in 1..span {
                            text.push(code)
                        }
                    }
                }
                continue;
            }
            let cell = node
                .ancestors()
                .any(|p| matches!(p.tag_name().name(), "td" | "th"));
            let heading = node
                .ancestors()
                .any(|p| matches!(p.tag_name().name(), "h1" | "h2" | "h3"));
            let style = layout::style(node, &linked);
            if !heading {
                let code = match name {
                    "strong" | "b" => Some(0),
                    "i" | "em" => Some(2),
                    "sup" => Some(4),
                    "sub" => Some(6),
                    "u" => Some(8),
                    "s" | "del" | "strike" => Some(10),
                    "code" => Some(12),
                    "span"
                        if style.contains("font-weight:bold")
                            || style.contains("font-weight:700") =>
                    {
                        Some(0)
                    }
                    "span" if style.contains("font-style:italic") => Some(2),
                    "span" if style.contains("text-decoration:underline") => Some(8),
                    "span" if style.contains("font-family:monospace") => Some(12),
                    _ => None,
                };
                if let Some(code) = code {
                    text.push(char::from_u32(0xe010 + code + if enter { 0 } else { 1 }).unwrap());
                    continue;
                }
            }
            if !cell
                && matches!(
                    name,
                    "p" | "div"
                        | "li"
                        | "br"
                        | "h1"
                        | "h2"
                        | "h3"
                        | "h4"
                        | "h5"
                        | "h6"
                        | "tr"
                        | "pre"
                        | "blockquote"
                        | "center"
                        | "figcaption"
                )
            {
                text.push('\n');
                if enter && !heading {
                    let parent = |tag: &str| node.ancestors().any(|p| p.has_tag_name(tag));
                    let mark = if name == "tr" {
                        if node.children().any(|t| t.has_tag_name("th")) {
                            Some('\u{e008}')
                        } else {
                            Some('\u{e007}')
                        }
                    } else if matches!(name, "h4" | "h5" | "h6") {
                        Some('\u{e005}')
                    } else if parent("blockquote") {
                        Some('\u{e001}')
                    } else if parent("li") {
                        Some('\u{e002}')
                    } else if parent("pre") {
                        Some('\u{e006}')
                    } else if parent("center")
                        || name == "figcaption"
                        || style.contains("text-align:center")
                        || node.attribute("align") == Some("center")
                    {
                        Some('\u{e003}')
                    } else if style.contains("text-align:right")
                        || node.attribute("align") == Some("right")
                    {
                        Some('\u{e004}')
                    } else {
                        None
                    };
                    if let Some(c) = mark {
                        text.push(c)
                    }
                }
            } else if name == "br" && enter {
                text.push(' ')
            }
        }
        let text = text
            .lines()
            .map(str::trim)
            .filter(|s| {
                s.chars()
                    .any(|c| !c.is_whitespace() && !('\u{e001}'..='\u{e02f}').contains(&c))
            })
            .collect::<Vec<_>>()
            .join("\n");

        let title = body
            .descendants()
            .find(|n| matches!(n.tag_name().name(), "h1" | "h2" | "h3"))
            .map(|n| {
                n.descendants()
                    .filter_map(|t| if t.is_text() { t.text() } else { None })
                    .collect::<String>()
            })
            .filter(|t| !t.trim().is_empty())
            .unwrap_or_else(|| format!("第 {} 节", chapters.len() + 1));
        let (level, nav_title) = nav.get(&filename).cloned().unwrap_or_default();
        let title = if title == format!("第 {} 节", chapters.len() + 1) && !nav_title.is_empty() {
            nav_title
        } else {
            title
        };
        let mut text = text;
        if text.is_empty() || text.trim() == title.trim() {
            if let Some(mark) = body
                .attribute("class")
                .unwrap_or("")
                .split_whitespace()
                .find_map(|v| backgrounds.get(v))
                .cloned()
                .and_then(|path| marker(path, None))
            {
                text.push_str(&mark)
            }
        }
        if !text.trim().is_empty() {
            chapters.push((
                format!("{}{}", "　".repeat(level), title.trim()),
                text.trim().to_string(),
            ));
        }
    }
    if chapters.is_empty() {
        return Err("没有可读的 EPUB 正文".into());
    }
    Ok(chapters)
}
#[test]
fn spine() {
    use std::io::Write;
    let path = std::env::temp_dir().join(format!("ink-test-{}.epub", std::process::id()));
    let mut z = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
    for (name,s) in [("META-INF/container.xml","<rootfile full-path='OPS/book.opf'/>"),("OPS/book.opf","<package><item id='a' href='a.xhtml'/><item id='b' href='b.xhtml'/><itemref idref='b'/><itemref idref='a'/></package>"),("OPS/a.xhtml","<body><p>后</p></body>"),("OPS/b.xhtml","<body><h1>起</h1><p>先</p><script>hide</script></body>")]{
 z.start_file(name,zip::write::SimpleFileOptions::default()).unwrap();z.write_all(s.as_bytes()).unwrap();
 }
    drop(z.finish().unwrap());
    let v = read(&std::fs::read(&path).unwrap()).unwrap();
    std::fs::remove_file(path).unwrap();
    assert_eq!(v[0].1, "起\n先");
    assert_eq!(v[1].1, "后");
}

pub fn image(bytes: &[u8]) -> bool {
    bytes.starts_with(b"\x89PNG\r\n\x1a\n")
        || bytes.starts_with(b"\xff\xd8\xff")
        || (bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP"))
}
// Cover extraction is optional. A malformed image must not block reading.
pub fn cover(bytes: &[u8]) -> Option<Vec<u8>> {
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).ok()?;
    let mut xml = |name: &str| -> Option<String> {
        let mut s = String::new();
        zip.by_name(name)
            .ok()?
            .take(4 * 1024 * 1024)
            .read_to_string(&mut s)
            .ok()?;
        Some(normalize(&s))
    };
    let container = xml("META-INF/container.xml")?;
    let doc = Document::parse(&container).ok()?;
    let root = doc.descendants().find_map(|n| n.attribute("full-path"))?;
    let package = xml(root)?;
    let manifest = Document::parse(&package).ok()?;
    let id = manifest
        .descendants()
        .find(|n| n.has_tag_name("meta") && n.attribute("name") == Some("cover"))
        .and_then(|n| n.attribute("content"));
    let (priority, item) = manifest
        .descendants()
        .filter(|n| n.has_tag_name("item") && n.attribute("href").is_some())
        .map(|n| {
            let score = if n
                .attribute("properties")
                .unwrap_or("")
                .split_whitespace()
                .any(|v| v == "cover-image")
            {
                3
            } else if id.is_some() && n.attribute("id") == id {
                2
            } else if n
                .attribute("media-type")
                .unwrap_or("")
                .starts_with("image/")
                && (n.attribute("id") == Some("cover")
                    || n.attribute("href")
                        .unwrap()
                        .to_ascii_lowercase()
                        .split('/')
                        .last()
                        .unwrap()
                        .starts_with("cover."))
            {
                1
            } else {
                0
            };
            (score, n)
        })
        .max_by_key(|v| v.0)?;
    if priority == 0 {
        return None;
    }
    let href = item.attribute("href")?;
    let decoded = percent_encoding::percent_decode_str(href.split('#').next()?)
        .decode_utf8()
        .ok()?;
    let mut parts = root.split('/').collect::<Vec<_>>();
    parts.pop();
    for p in decoded.split('/') {
        match p {
            "." | "" => {}
            ".." => {
                parts.pop()?;
            }
            _ => parts.push(p),
        }
    }
    let mut f = zip.by_name(&parts.join("/")).ok()?;
    if f.size() > 12 * 1024 * 1024 {
        return None;
    }
    let mut data = Vec::new();
    f.by_ref()
        .take(12 * 1024 * 1024 + 1)
        .read_to_end(&mut data)
        .ok()?;
    (data.len() <= 12 * 1024 * 1024 && image(&data)).then_some(data)
}

#[test]
fn rich_spine() {
    use std::io::Write;
    let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name,xml) in [
       ("META-INF/container.xml","<rootfile full-path='OPS/book.opf'/>"),
       ("OPS/book.opf","<package><item id='a' href='a.xhtml'/><item properties='nav' href='nav.xhtml'/><itemref idref='a'/></package>"),
       ("OPS/nav.xhtml","<nav><ol><li>卷一<ol><li><a href='a.xhtml#s'>开端</a></li></ol></li></ol></nav>"),
       ("OPS/book.css","p.right{text-align: right} .bold {font-weight: bold}"),
       ("OPS/a.xhtml","<html><head><link href='book.css'/></head><body><p class='right'>天<span class='bold'>地</span>玄<a class='noteref' href='note.xhtml#fn1'>[1]</a></p><table><tr><td colspan='2'>甲</td></tr></table><svg viewBox='0 0 8 8' onload='bad'><script>bad</script><circle r='3'/></svg></body></html>"),
       ("OPS/note.xhtml","<body><aside id='fn1'>注解</aside></body>"),
    ]{
        z.start_file(name,zip::write::SimpleFileOptions::default()).unwrap();
        z.write_all(xml.as_bytes()).unwrap();
    }
    let mut images = Vec::new();
    let pages = illustrated(&z.finish().unwrap().into_inner(), &mut images).unwrap();
    assert_eq!(pages[0].0, "　开端");
    assert!(pages[0]
        .1
        .contains("\u{e004}天\u{e010}地\u{e011}玄\u{e030}注解\u{e031}[1]\u{e032}"));
    assert!(pages[0].1.contains("\u{e007}\u{e00a}甲"));
    let svg = std::str::from_utf8(&images[0]).unwrap();
    assert!(svg.contains("circle") && !svg.contains("bad"));
}
