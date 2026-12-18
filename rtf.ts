// RTF group-local code pages, Unicode code units and ANSI fallback lengths.
export function rtf(input: Uint8Array) {
  let text = "";
  for (let i = 0; i < input.length; i += 8192)
    text += String.fromCharCode(...input.subarray(i, i + 8192));
  if (!/^\s*\{\\rtf\d/.test(text)) throw Error("RTF 文件头无效");
  let state = { skip: false, uc: 1, page: 1252, hidden: false },
    fallback = 0;
  const stack: (typeof state)[] = [],
    out: string[] = [],
    buffer: number[] = [],
    fonts = new Map<number, number>();
  const pages: Record<number, number> = {
    128: 932,
    129: 949,
    134: 936,
    136: 950,
    161: 1253,
    162: 1254,
    177: 1255,
    178: 1256,
    186: 1257,
    204: 1251,
    238: 1250,
  };
  const labels: Record<number, string> = {
    932: "shift_jis",
    936: "gb18030",
    950: "big5",
    949: "euc-kr",
    65001: "utf-8",
  };
  let font = 0,
    base = 1252;
  function flush() {
    if (buffer.length && !state.skip && !state.hidden) {
      let decoder: TextDecoder;
      try {
        decoder = new TextDecoder(
          labels[state.page] || "windows-" + state.page,
        );
      } catch {
        decoder = new TextDecoder("windows-1252");
      }
      out.push(decoder.decode(Uint8Array.from(buffer)));
    }
    buffer.length = 0;
  }
  const specials: Record<string, string> = {
    par: "\n",
    line: "\n",
    page: "\n",
    sect: "\n",
    row: "\n",
    cell: "\t",
    tab: "\t",
    emdash: "—",
    endash: "–",
    bullet: "•",
    lquote: "‘",
    rquote: "’",
    ldblquote: "“",
    rdblquote: "”",
    "~": " ",
    _: "‑",
  };
  const re =
    /\\(?:'([\da-fA-F]{2})|([a-zA-Z]+)(-?\d+)? ?|([\s\S]))|([{}])|([^{}\\\r\n]+)/g;
  for (const m of text.matchAll(re)) {
    if (m[6] || m[1] || ["\\", "{", "}"].includes(m[4])) {
      if (state.skip || state.hidden) continue;
      const raw = m[6] || m[4] || String.fromCharCode(parseInt(m[1], 16));
      for (let j = 0; j < raw.length; j++) {
        if (fallback) fallback--;
        else buffer.push(raw.charCodeAt(j));
        if (buffer.length > 65536 && raw.charCodeAt(j) < 128) flush();
      }
      continue;
    }
    flush();
    if (m[5]) {
      fallback = 0;
      if (m[5] === "{") stack.push({ ...state });
      else state = stack.pop() ?? state;
      continue;
    }
    const k = m[2] || m[4],
      n = Number(m[3]);
    if (
      k === "*" ||
      /^(fonttbl|colortbl|stylesheet|info|pict|object|filetbl|header\w*|footer\w*|fldinst|listtable|listoverridetable|xmlnstbl|datastore|themedata|generator|shppict|nonshppict)$/.test(
        k,
      )
    )
      state.skip = true;
    if (k === "bin" && n > 0) throw Error("暂不支持包含二进制对象的 RTF");
    if (k === "f") {
      font = n;
      state.page = fonts.get(font) ?? base;
    }
    if (k === "fcharset") fonts.set(font, pages[n] || base);
    if (k === "ansicpg") state.page = base = n;
    if (k === "v") state.hidden = n !== 0;
    if (k === "uc") state.uc = Math.min(255, Math.max(0, n));
    if (state.skip || state.hidden) continue;
    if (k === "u") {
      out.push(String.fromCharCode(n & 65535));
      fallback = state.uc;
    } else if (Object.hasOwn(specials, k)) {
      if (fallback) fallback--;
      else out.push(specials[k]);
    }
  }
  flush();
  const result = out.join("").trim();
  if (!result) throw Error("RTF 没有可读正文");
  return result;
}
