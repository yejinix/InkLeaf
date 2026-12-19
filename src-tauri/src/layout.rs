use super::resolve;
use roxmltree::{Document, Node};
use std::collections::HashMap;

// Keep a narrow set of presentation hints. Never inject author CSS into the webview.
pub type Styles = HashMap<String, String>;
pub fn rules(sheet: &str) -> Styles {
    let mut styles = Styles::new();
    for block in sheet.split('}') {
        let Some((selectors, body)) = block.split_once('{') else {
            continue;
        };
        let props = body
            .split_whitespace()
            .collect::<String>()
            .to_ascii_lowercase();
        for sel in selectors.split(',').take(24) {
            let key = sel.rsplit("*/").next().unwrap_or("").trim();
            if !key.is_empty()
                && key.len() < 96
                && key
                    .chars()
                    .all(|c| c.is_alphanumeric() || ".-_#".contains(c))
            {
                let entry = styles.entry(key.to_owned()).or_default();
                if entry.len() < 1024 {
                    entry.push_str(&props.chars().take(1024).collect::<String>());
                    entry.push(';');
                }
            }
        }
    }
    styles
}
pub fn style(n: Node, sheets: &[&Styles]) -> String {
    let tag = n.tag_name().name();
    let mut props = String::new();
    for sheet in sheets {
        if let Some(s) = sheet.get(tag) {
            props.push_str(s)
        }
        for class in n
            .attribute("class")
            .unwrap_or("")
            .split_whitespace()
            .take(12)
        {
            for key in [format!(".{class}"), format!("{tag}.{class}")] {
                if let Some(s) = sheet.get(&key) {
                    props.push_str(s)
                }
            }
        }
        if let Some(id) = n.attribute("id") {
            if let Some(s) = sheet.get(&format!("#{id}")) {
                props.push_str(s)
            }
        }
    }
    props.push_str(
        &n.attribute("style")
            .unwrap_or("")
            .split_whitespace()
            .collect::<String>()
            .to_ascii_lowercase(),
    );
    props
}
fn plain(node: Node) -> String {
    node.descendants()
        .filter(|n| {
            n.is_text()
                && !n
                    .ancestors()
                    .any(|p| matches!(p.tag_name().name(), "script" | "style" | "iframe"))
        })
        .filter_map(|n| n.text())
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}
pub fn navigation(file: &str, xml: &str) -> HashMap<String, (usize, String)> {
    let mut map = HashMap::new();
    let Ok(doc) = Document::parse(xml) else {
        return map;
    };
    let toc = doc
        .descendants()
        .find(|n| {
            n.has_tag_name("nav")
                && n.attributes()
                    .any(|a| a.name() == "type" && a.value().split_whitespace().any(|s| s == "toc"))
        })
        .or_else(|| {
            doc.descendants()
                .find(|n| n.has_tag_name("navMap") || n.has_tag_name("nav"))
        });
    let Some(toc) = toc else { return map };
    for n in toc.descendants() {
        let (href, label) = if n.has_tag_name("a") {
            (n.attribute("href"), Some(n))
        } else if n.has_tag_name("navPoint") {
            (
                n.children()
                    .find(|c| c.has_tag_name("content"))
                    .and_then(|c| c.attribute("src")),
                n.children().find(|c| c.has_tag_name("navLabel")),
            )
        } else {
            continue;
        };
        if let (Some(path), Some(label)) = (href.and_then(|h| resolve(file, h)), label) {
            let level = n
                .ancestors()
                .filter(|p| p.has_tag_name("navPoint") || p.has_tag_name("li"))
                .count()
                .saturating_sub(1)
                .min(5);
            let title = plain(label);
            if !title.is_empty() {
                map.entry(path).or_insert((level, title));
            }
        }
    }
    map
}
pub fn notes(doc: &Document) -> HashMap<String, String> {
    let mut notes = HashMap::new();
    for n in doc.descendants().filter(|n| n.is_element()) {
        let Some(id) = n.attribute("id") else {
            continue;
        };
        if n.has_tag_name("aside")
            || n.attributes().any(|a| {
                matches!(a.name(), "type" | "class" | "role")
                    && ["footnote", "endnote", "doc-note"]
                        .iter()
                        .any(|v| a.value().contains(v))
            })
            || id.starts_with("fn")
        {
            let content: String = plain(n)
                .chars()
                .filter(|c| !('\u{e000}'..='\u{e03f}').contains(c))
                .take(2000)
                .collect();
            if !content.is_empty() {
                notes.insert(id.to_owned(), content);
            }
        }
    }
    notes
}
// Only static geometry, text and local colors. Images wrapped by SVG use the raster path.
pub fn vector(xml: &str) -> Option<Vec<u8>> {
    if xml.len() > 2 * 1024 * 1024 {
        return None;
    }
    let doc = Document::parse(xml).ok()?;
    let root = doc.root_element();
    if !root.has_tag_name("svg") || root.descendants().any(|n| n.has_tag_name("image")) {
        return None;
    }
    fn write(n: Node, out: &mut String, depth: u8) {
        if depth > 32 {
            return;
        }
        let tag = n.tag_name().name();
        if !matches!(
            tag,
            "svg"
                | "g"
                | "rect"
                | "path"
                | "circle"
                | "ellipse"
                | "line"
                | "polygon"
                | "polyline"
                | "text"
                | "tspan"
        ) {
            return;
        }
        out.push('<');
        out.push_str(tag);
        if depth == 0 {
            out.push_str(" xmlns=\"http://www.w3.org/2000/svg\"")
        }
        for a in n.attributes() {
            if matches!(
                a.name(),
                "viewBox"
                    | "width"
                    | "height"
                    | "x"
                    | "y"
                    | "x1"
                    | "y1"
                    | "x2"
                    | "y2"
                    | "cx"
                    | "cy"
                    | "r"
                    | "rx"
                    | "ry"
                    | "d"
                    | "points"
                    | "transform"
                    | "fill"
                    | "stroke"
                    | "stroke-width"
                    | "opacity"
                    | "font-size"
                    | "text-anchor"
                    | "fill-rule"
            ) && !a.value().to_ascii_lowercase().contains("url")
                && a.value()
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || " .,#+-%()".contains(c))
            {
                out.push_str(&format!(" {}=\"{}\"", a.name(), a.value()));
            }
        }
        out.push('>');
        for child in n.children() {
            if child.is_text() && matches!(tag, "text" | "tspan") {
                out.push_str(
                    &child
                        .text()
                        .unwrap_or("")
                        .replace('&', "&amp;")
                        .replace('<', "&lt;")
                        .replace('>', "&gt;"),
                );
            } else if child.is_element() {
                write(child, out, depth + 1)
            }
        }
        out.push_str(&format!("</{tag}>"));
    }
    let mut out = String::new();
    write(root, &mut out, 0);
    Some(out.into_bytes())
}
