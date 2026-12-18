import type { Kf8, Mobi } from "@lingo-reader/mobi-parser";
import { zipSync, strToU8 } from "fflate";
type Files = Record<string, Uint8Array>;
const xml = (s: string) =>
  s
    .replace(/[\x00-\x08\x0b\x0c\x0e-\x1f]/g, "")
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;");
function decode64(value: string) {
  const b = atob(value.replace(/\s/g, ""));
  return Uint8Array.from(b, (c) => c.charCodeAt(0));
}
// Convert local assets and a whitelist of semantic tags only; no book scripts or remote resources.
function volume() {
  const files: Files = {},
    ids = new Map<string, string>();
  let count = 0,
    manifest = "",
    spine = "",
    remaining = 192 * 1024 * 1024;
  function picture(key: string, data: Uint8Array) {
    if (
      !data.length ||
      data.length > 16 * 1024 * 1024 ||
      data.length > remaining
    )
      return;
    const path =
      "art" +
      ids.size +
      (data[0] === 137 ? ".png" : data[0] === 255 ? ".jpg" : ".webp");
    remaining -= data.length;
    ids.set(key, path);
    files[path] = data;
  }
  function nodes(root: Node, depth = 0): string {
    if (depth > 96) return "";
    if (root.nodeType === 3) return xml(root.textContent ?? "");
    if (!(root instanceof Element)) return "";
    const tag = root.localName.toLowerCase();
    if (
      [
        "script",
        "style",
        "iframe",
        "form",
        "object",
        "head",
        "binary",
        "metadata",
        "svg",
      ].includes(tag)
    )
      return "";
    if (tag === "image" || tag === "img") {
      const key =
        root.getAttribute("src") ||
        root.getAttributeNS("http://www.w3.org/1999/xlink", "href") ||
        root.getAttribute("href") ||
        "";
      const path = ids.get(key.replace(/^#/, ""));
      return path ? '<img src="' + path + '"/>' : "";
    }
    if (tag === "br" || tag === "empty-line") return "<br/>";
    const content = Array.from(root.childNodes, (v) =>
      nodes(v, depth + 1),
    ).join("");
    const map: Record<string, string> = {
      title: "h2",
      subtitle: "h3",
      emphasis: "em",
      cite: "blockquote",
      epigraph: "blockquote",
      v: "p",
      poem: "blockquote",
      stanza: "div",
      "text-author": "em",
      annotation: "blockquote",
      center: "center",
    };
    const name = map[tag] ?? tag;
    if (
      !/^(h[1-6]|p|blockquote|strong|b|i|em|u|s|sub|sup|ul|ol|li|pre|table|tr|td|th|div|center)$/.test(
        name,
      )
    )
      return content;
    return "<" + name + ">" + content + "</" + name + ">";
  }
  function page(raw: string) {
    if (!raw.replace(/<[^>]*>/g, "").trim() && !raw.includes("<img ")) return;
    const id = "c" + count++;
    files[id + ".xhtml"] = strToU8("<html><body>" + raw + "</body></html>");
    manifest +=
      '<item id="' +
      id +
      '" href="' +
      id +
      '.xhtml" media-type="application/xhtml+xml"/>';
    spine += '<itemref idref="' + id + '"/>';
  }
  function finish(cover: string) {
    if (!count) throw Error("未解析出可读内容");
    const src = ids.get(cover);
    files["META-INF/container.xml"] = strToU8(
      '<container><rootfiles><rootfile full-path="book.opf"/></rootfiles></container>',
    );
    files["book.opf"] = strToU8(
      "<package><metadata>" +
        (src ? '<meta name="cover" content="cover"/>' : "") +
        "</metadata><manifest>" +
        manifest +
        (src
          ? '<item id="cover" href="' + src + '" media-type="image/jpeg"/>'
          : "") +
        "</manifest><spine>" +
        spine +
        "</spine></package>",
    );
    return zipSync(files, { level: 0 });
  }
  return { picture, nodes, page, finish, ids };
}
async function fb2(file: File) {
  const data = new Uint8Array(await file.arrayBuffer());
  const enc =
    data[0] === 255
      ? "utf-16le"
      : data[0] === 254
        ? "utf-16be"
        : new TextDecoder()
            .decode(data.subarray(0, 150))
            .match(/<\?xml[^>]*encoding=['"]([^'"]+)/i)?.[1] || "utf-8";
  const text = new TextDecoder(enc).decode(data);
  if (/<!ENTITY/i.test(text)) throw Error("不支持含自定义实体的 FB2");
  const doc = new DOMParser().parseFromString(text, "application/xml");
  if (doc.documentElement.localName !== "FictionBook")
    throw Error("FB2 结构或编码不正确");
  const book = volume();
  for (const item of doc.getElementsByTagNameNS("*", "binary")) {
    try {
      book.picture(item.id, decode64(item.textContent || ""));
    } catch {
      /* ignore broken pictures */
    }
  }
  const cover = doc
    .getElementsByTagNameNS("*", "coverpage")[0]
    ?.getElementsByTagNameNS("*", "image")[0];
  function section(el: Element) {
    let raw = "";
    for (const node of el.children) {
      if (node.localName === "section") {
        book.page(raw);
        raw = "";
        section(node);
      } else raw += book.nodes(node);
    }
    book.page(raw);
  }
  for (const body of doc.getElementsByTagNameNS("*", "body")) section(body);
  return book.finish(
    (
      cover?.getAttributeNS("http://www.w3.org/1999/xlink", "href") ||
      cover?.getAttribute("href") ||
      ""
    ).replace(/^#/, ""),
  );
}
// mobi-parser follows EXTH 121 even from initMobiFile. Determine which reader
// belongs to the selected rendition before giving either reader the bytes.
function kindleRendition(data: Uint8Array) {
  const v = new DataView(data.buffer, data.byteOffset, data.byteLength);
  const invalid = () => new Error("Kindle 文件头或 KF8 分界记录无效");
  if (v.byteLength < 78) throw invalid();
  const count = v.getUint16(76), directoryEnd = 78 + count * 8;
  if (!count || directoryEnd > v.byteLength) throw invalid();

  function header(i: number) {
    if (i >= count) throw invalid();
    const at = v.getUint32(78 + i * 8);
    const end = i + 1 === count ? v.byteLength : v.getUint32(78 + (i + 1) * 8);
    if (at < directoryEnd || end > v.byteLength || at + 40 > end ||
        v.getUint32(at + 16) !== 0x4d4f4249) throw invalid();
    if (v.getUint16(at + 12)) throw Error("不支持受 DRM 保护的 Kindle 书籍");
    return { at, end, version: v.getUint32(at + 36) };
  }

  const { at, end, version } = header(0);
  if (version >= 8) return { reader: "kf8" } as const;
  if (at + 132 > end || !(v.getUint32(at + 128) & 0x40))
    return { reader: "mobi" } as const;

  const exth = at + 16 + v.getUint32(at + 20);
  if (exth < at + 132 || exth + 12 > end || v.getUint32(exth) !== 0x45585448) throw invalid();
  const limit = exth + v.getUint32(exth + 4);
  if (limit < exth + 12 || limit > end) throw invalid();
  const entries = v.getUint32(exth + 8);
  let pos = exth + 12, boundaryField: number | undefined;
  for (let i = 0; i < entries; i++) {
    if (pos + 8 > limit) throw invalid();
    const size = v.getUint32(pos + 4);
    if (size < 8 || pos + size > limit) throw invalid();
    if (v.getUint32(pos) === 121) {
      if (size !== 12 || boundaryField !== undefined) throw invalid();
      boundaryField = pos + 8;
    }
    pos += size;
  }
  if (boundaryField === undefined || v.getUint32(boundaryField) === 0xffffffff)
    return { reader: "mobi" } as const;
  const second = v.getUint32(boundaryField);
  if (second === 0 || header(second).version < 8) throw invalid();
  return { reader: "dual", boundaryField } as const;
}

async function kindle(file: File) {
  const data = new Uint8Array(await file.arrayBuffer());
  const kind = kindleRendition(data);
  const { initKf8File, initMobiFile } = await import("@lingo-reader/mobi-parser");
  if (kind.reader === "mobi") return convertKindle(await initMobiFile(data));
  if (kind.reader === "kf8") return convertKindle(await initKf8File(data));

  // Prefer intact KF8 layout. Some hybrids lack usable KF8 flow/fragment
  // indexes; in that case read the complete, independently encoded MOBI body.
  try {
    return await convertKindle(await initKf8File(data));
  } catch {
    // Only the File.arrayBuffer() copy changes. Keep original record numbers
    // and all shared images. The sentinel tells mobi-parser to stay on MOBI.
    new DataView(data.buffer).setUint32(kind.boundaryField, 0xffffffff);
    return convertKindle(await initMobiFile(data));
  }
}

async function convertKindle(source: Kf8 | Mobi) {
  const book = volume();
  async function add(key: string) {
    if (!key || book.ids.has(key)) return;
    try {
      if (
        key.startsWith("blob:" + location.origin + "/") ||
        key.startsWith("blob:null/")
      )
        book.picture(
          key,
          new Uint8Array(await (await fetch(key)).arrayBuffer()),
        );
      else if (/^data:image\/(png|jpeg|webp);base64,/i.test(key))
        book.picture(key, decode64(key.split(",")[1]));
    } catch {
      /* optional artwork */
    }
  }
  try {
    let cover = "";
    try {
      cover = source.getCoverImage();
      await add(cover);
    } catch {
      /* no cover */
    }
    const template = document.createElement("template");
    for (const entry of source.getSpine()) {
      const chapter = source.loadChapter(entry.id);
      if (!chapter) continue;
      template.innerHTML = chapter.html;
      for (const img of template.content.querySelectorAll("img"))
        await add(img.getAttribute("src") || "");
      const raw = Array.from(template.content.childNodes, (n) =>
        book.nodes(n),
      ).join("");
      for (const part of raw.split(/(?=<h[12]>)/i)) book.page(part);
    }
    return book.finish(cover);
  } finally {
    source.destroy();
  }
}
export async function prepare(
  file: File,
  report: (s: string) => void,
): Promise<ArrayBuffer> {
  const ext = file.name.split(".").pop()?.toLowerCase();
  if (ext === "epub" || ext === "txt") return file.arrayBuffer();
  if (ext === "pdf") return (await import("./pdf")).packPDF(file, report);
  const data =
    ext === "rtf"
      ? strToU8(
          (await import("./rtf")).rtf(new Uint8Array(await file.arrayBuffer())),
        )
      : ext === "fb2"
        ? await fb2(file)
        : await kindle(file);
  return data.slice().buffer;
}
