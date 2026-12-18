import {
  getDocument,
  GlobalWorkerOptions,
  TextLayer,
  type PDFDocumentProxy,
} from "pdfjs-dist";
import worker from "pdfjs-dist/build/pdf.worker.min.mjs?url";
import { zipSync, strToU8 } from "fflate";
import { invoke } from "@tauri-apps/api/core";
GlobalWorkerOptions.workerSrc = worker;
function open(data: Uint8Array) {
  const url = new URL("/pdf-assets/", location.href).href;
  const task = getDocument({
    data,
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
export async function packPDF(
  file: File,
  report: (s: string) => void,
): Promise<ArrayBuffer> {
  const data = new Uint8Array(await file.arrayBuffer());
  const doc = await open(data.slice()),
    pages: string[] = [];
  try {
    for (let i = 1; i <= doc.numPages; i++) {
      report("正在索引 PDF · " + i + " / " + doc.numPages);
      const page = await doc.getPage(i);
      const text = await page.getTextContent().catch(() => ({ items: [] }));
      pages.push(
        text.items
          .map((t) => ("str" in t ? t.str + (t.hasEOL ? "\n" : "") : ""))
          .join("")
          .replaceAll("\0", ""),
      );
      page.cleanup();
    }
    return zipSync(
      { "document.pdf": data, text: strToU8(pages.join("\0")) },
      { level: 0 },
    ).slice().buffer;
  } finally {
    await doc.loadingTask.destroy();
  }
}
let doc: PDFDocumentProxy | undefined,
  bookId = -1;
export function release() {
  if (doc) void doc.loadingTask.destroy();
  doc = undefined;
  bookId = -1;
}
export async function draw(el: HTMLElement, id: number, n: number) {
  if (!doc || bookId !== id) {
    release();
    doc = await open(
      new Uint8Array(await invoke<ArrayBuffer>("pdf_bytes", { id })),
    );
    bookId = id;
  }
  const page = await doc.getPage(n + 1);
  const base = page.getViewport({ scale: 1 });
  const scale = Math.min(3, 2800 / Math.max(base.width, base.height));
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
  el.replaceChildren(sheet);
  fit(el);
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
}
export function fit(el: HTMLElement) {
  const sheet = el.firstElementChild as HTMLElement | null;
  if (!sheet) return;
  const ratio = Math.min(
    el.clientWidth / sheet.offsetWidth,
    el.clientHeight / sheet.offsetHeight,
  );
  sheet.style.transform = "translate(-50%,-50%) scale(" + ratio + ")";
}
