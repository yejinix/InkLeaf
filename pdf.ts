import {
  getDocument,
  PDFDataRangeTransport,
  GlobalWorkerOptions,
  TextLayer,
  type PDFDocumentProxy,
} from "pdfjs-dist";
import worker from "pdfjs-dist/build/pdf.worker.min.mjs?url";
import { invoke } from "@tauri-apps/api/core";
GlobalWorkerOptions.workerSrc = worker;
const block = 1024 * 1024;
async function open(source: File | number) {
  const size =
    typeof source === "number"
      ? await invoke<number>("pdf_size", { id: source })
      : source.size;
  async function slice(start: number, end: number) {
    if (typeof source !== "number")
      return new Uint8Array(await source.slice(start, end).arrayBuffer());
    const bytes = new Uint8Array(end - start);
    for (let i = start; i < end; i += block) {
      const part = await invoke<ArrayBuffer>("pdf_range", {
        id: source,
        start: i,
        end: Math.min(i + block, end),
      });
      bytes.set(new Uint8Array(part), i - start);
    }
    return bytes;
  }
  const initial = await slice(0, Math.min(size, 256 * 1024));
  const range = new PDFDataRangeTransport(size, initial, true);
  let stopped = false;
  range.abort = () => {
    stopped = true;
  };
  range.requestDataRange = (start, end) => {
    void slice(start, end)
      .then((bytes) => {
        if (!stopped) range.onDataRange(start, bytes);
      })
      .catch(() => {
        if (!stopped) void task.destroy();
      });
  };
  const url = new URL("/pdf-assets/", location.href).href;
  const task = getDocument({
    range,
    rangeChunkSize: 256 * 1024,
    disableAutoFetch: true,
    disableStream: true,
    cMapUrl: url + "cmaps/",
    cMapPacked: true,
    standardFontDataUrl: url + "standard_fonts/",
    wasmUrl: url + "wasm/",
    iccUrl: url + "iccs/",
    useWasm: false,
  });
  task.onPassword = () => {
    void task.destroy();
  };
  return task.promise.catch(() => {
    throw Error("无法读取 PDF，请确认文件完整且未加密");
  });
}
export async function importPDF(file: File, report: (s: string) => void) {
  if (file.size > 512 * block) throw Error("PDF 超过 512 MB");
  const document = await open(file);
  const pages = document.numPages;
  await document.loadingTask.destroy();
  await invoke("pdf_begin", { size: file.size });
  try {
    for (let offset = 0; offset < file.size; offset += block) {
      report("正在导入 PDF · " + Math.floor((offset / file.size) * 100) + "%");
      await invoke(
        "pdf_chunk",
        await file.slice(offset, offset + block).arrayBuffer(),
      );
    }
    return await invoke<number>("pdf_finish", { name: file.name, pages });
  } finally {
    await invoke("pdf_begin", { size: 0 });
  }
}

// NULL page bodies are durable checkpoints. A closed window only loses the current batch.
export async function indexPDF(
  id: number,
  start: number,
  report: (s: string) => void,
) {
  const document = await open(id);
  try {
    for (let i = start; i < document.numPages;) {
      const first = i,
        batch: string[] = [];
      let size = 0;
      while (i < document.numPages && batch.length < 12 && size < 256 * 1024) {
        const page = await document.getPage(++i);
        try {
          const content = await page.getTextContent();
          const line = content.items
            .map((t) => ("str" in t ? t.str + (t.hasEOL ? "\n" : "") : ""))
            .join("")
            .replaceAll("\0", "");
          batch.push(line);
          size += line.length;
        } finally {
          page.cleanup();
        }
      }
      await invoke("pdf_index", { id, start: first, text: batch });
      report(i + " / " + document.numPages);
      await new Promise((resolve) => setTimeout(resolve, 25));
    }
  } finally {
    await document.loadingTask.destroy();
  }
}
let doc: PDFDocumentProxy | undefined,
  bookId = -1;
export function release() {
  if (doc) void doc.loadingTask.destroy();
  doc = undefined;
  bookId = -1;
}
export async function draw(
  el: HTMLElement,
  id: number,
  n: number,
  count = 1,
  zoom = 1,
) {
  if (!doc || bookId !== id) {
    release();
    doc = await open(id);
    bookId = id;
  }
  const sheets: HTMLElement[] = [];
  for (let i = 0; i < count; i++)
    sheets.push(
      await renderPage(doc, n + i, el.clientWidth / count, el.clientHeight),
    );
  // Clip each transformed canvas to its actual display size so zoom has no blank scroll area.
  el.replaceChildren(
    ...sheets.map((sheet) => {
      const frame = document.createElement("div");
      frame.className = "pdfFrame";
      frame.append(sheet);
      return frame;
    }),
  );
  el.scrollTop = el.scrollLeft = 0;
  fit(el, zoom);
}
async function renderPage(
  doc: PDFDocumentProxy,
  n: number,
  width: number,
  height: number,
) {
  const page = await doc.getPage(n + 1);
  const base = page.getViewport({ scale: 1 });
  const fitScale = Math.min(width / base.width, height / base.height);
  const scale = Math.min(
    Math.max(1, fitScale * devicePixelRatio * 1.6),
    2800 / Math.max(base.width, base.height),
  );
  const view = page.getViewport({ scale });
  const canvas = document.createElement("canvas");
  canvas.width = Math.ceil(view.width);
  canvas.height = Math.ceil(view.height);
  const sheet = document.createElement("div"),
    layer = document.createElement("div");
  sheet.className = "pdfSheet";
  layer.className = "pdfText";
  sheet.style.width = canvas.width + "px";
  sheet.style.height = canvas.height + "px";
  sheet.style.setProperty("--total-scale-factor", String(scale));
  sheet.append(canvas, layer);
  await page.render({ canvas, viewport: view }).promise;
  sheet.dataset.page = String(n);
  try {
    const text = new TextLayer({
      textContentSource: await page.getTextContent(),
      container: layer,
      viewport: view,
    });
    await text.render();
  } catch {
    layer.replaceChildren();
  }
  page.cleanup();
  return sheet;
}
export function fit(el: HTMLElement, zoom = 1) {
  const sheets = Array.from(el.children) as HTMLElement[];
  const gap = 12;
  const w = (el.clientWidth - gap * (sheets.length - 1)) / sheets.length;
  let x = 0;
  for (const frame of sheets) {
    const sheet = frame.firstElementChild as HTMLElement;
    const ratio =
      Math.min(w / sheet.offsetWidth, el.clientHeight / sheet.offsetHeight) *
      zoom;
    frame.style.width = sheet.offsetWidth * ratio + "px";
    frame.style.height = sheet.offsetHeight * ratio + "px";
    frame.style.left = x + (w * zoom - sheet.offsetWidth * ratio) / 2 + "px";
    frame.style.top =
      Math.max(0, (el.clientHeight - sheet.offsetHeight * ratio) / 2) + "px";
    sheet.style.transform = "scale(" + ratio + ")";
    x += w * zoom + gap;
  }
}
