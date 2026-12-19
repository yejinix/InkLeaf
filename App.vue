<script setup lang="ts">
import { ref, computed, onMounted, nextTick, watch } from "vue";
import { prepare } from "./formats";
import RichLine from "./RichLine";
import ReaderDirectory from "./ReaderDirectory.vue";
import { defineStore } from "pinia";
import { invoke } from "@tauri-apps/api/core";
import {
  X,
  Minimize,
  Check,
  Bookmark,
  NotebookPen,
  Columns2,
  FolderPlus,
  Pencil,
  Underline,
  FolderOpen,
  ImagePlus,
  BookOpen,
  Library,
  Clock3,
  Plus,
  Search,
  Trash2,
  ArrowLeft,
  List,
  Settings2,
  ChevronLeft,
  ChevronRight,
  Expand,
  Upload,
  Leaf,
} from "lucide-vue-next";
type Book = {
  id: number;
  title: string;
  encoding: string;
  count: number;
  idx: number;
  pos: number;
  updated: number;
  has_cover: boolean;
};
const fonts = [
  { name: "宋体", family: '"STSong","SimSun",serif' },
  { name: "黑体", family: '"Microsoft YaHei","Microsoft YaHei UI",sans-serif' },
  { name: "楷体", family: '"KaiTi","STKaiti",serif' },
  { name: "仿宋", family: '"FangSong","STFangsong",serif' },
];
const prefs = defineStore("prefs", {
  state: () => ({
    size: 21,
    line: 1.95,
    width: 720,
    theme: 0,
    font: 0,
    gap: 0.38,
    animate: true,
    dual: false,
    ...JSON.parse(localStorage.getItem("prefs") || "{}"),
  }),
})();
prefs.$subscribe(() =>
  localStorage.setItem("prefs", JSON.stringify(prefs.$state)),
);
const list = ref<Book[]>([]),
  current = ref<Book>(),
  titles = ref<string[]>([]),
  body = ref(""),
  paper = ref<HTMLElement>(),
  query = ref(""),
  recent = ref(false),
  busy = ref(false),
  error = ref(""),
  menu = ref(false),
  settings = ref(false),
  focus = ref(false),
  pending = ref<Book>();
const formatTitle = (s: string) =>
  s
    .replace(/[\u2002\u2003]/g, "")
    .replace(
      /^(第[〇零一二三四五六七八九十百千万两\d]+[章部卷回])\s*(?=\S)/u,
      "$1　",
    );
const photos = ref<Record<string, string>>({});
const footnote = ref("");
function openFootnote(event: MouseEvent) {
  const note = (event.target as Element).closest<HTMLElement>(".footnoteLink")
    ?.dataset.note;
  if (note) footnote.value = note;
}
const viewer = ref(""),
  scale = ref(1),
  offset = ref({ x: 0, y: 0 });
let origin = { x: 0, y: 0 };
function showImage(url: string) {
  viewer.value = url;
  scale.value = 1;
  offset.value = { x: 0, y: 0 };
}
function dragStart(e: PointerEvent) {
  (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
  origin = { x: e.clientX - offset.value.x, y: e.clientY - offset.value.y };
}
function dragMove(e: PointerEvent) {
  if ((e.currentTarget as HTMLElement).hasPointerCapture(e.pointerId))
    offset.value = { x: e.clientX - origin.x, y: e.clientY - origin.y };
}
function zoom(delta: number) {
  scale.value = Math.min(5, Math.max(1, scale.value + delta));
  if (scale.value === 1) offset.value = { x: 0, y: 0 };
}
function releasePhotos() {
  for (const url of Object.values(photos.value)) URL.revokeObjectURL(url);
  photos.value = {};
  viewer.value = "";
}
async function illustrations(id: number, text: string) {
  const urls: Record<string, string> = {};
  const keys = new Set(
    text.split("\n").filter((s) => /^\ue000img:\d+$/.test(s)),
  );
  const queue = keys.values();
  async function load() {
    for (const key of queue) {
      try {
        const data = await invoke<ArrayBuffer>("picture", {
          id,
          num: Number(key.slice(5)),
        });
        const first = new Uint8Array(data)[0];
        urls[key] = URL.createObjectURL(
          new Blob([data], {
            type:
              first === 137
                ? "image/png"
                : first === 255
                  ? "image/jpeg"
                  : first === 60
                    ? "image/svg+xml"
                    : "image/webp",
          }),
        );
      } catch {
        error.value = "部分插图未能加载";
      }
    }
  }
  await Promise.all(Array.from({ length: Math.min(3, keys.size) }, load));
  return urls;
}

const rich = (b?: Book) =>
  !!b && ["EPUB", "MOBI", "AZW3", "FB2"].includes(b.encoding);
const fixed = computed(() => current.value?.encoding === "PDF");
const pdfZoom = ref(1);
const pdfCount = computed(() =>
  fixed.value &&
  prefs.dual &&
  current.value &&
  current.value.idx + 1 < current.value.count
    ? 2
    : 1,
);
function magnify(delta: number) {
  pdfZoom.value = delta ? Math.min(3, Math.max(1, pdfZoom.value + delta)) : 1;
  if (pdfHost.value) pdfEngine?.fit(pdfHost.value, pdfZoom.value);
}
function toggleSpread() {
  if (busy.value) return;
  prefs.dual = !prefs.dual;
  if (fixed.value && current.value) read(current.value);
}
const pdfHost = ref<HTMLElement>();
let pdfEngine: typeof import("./pdf") | undefined;
const page = computed(() => {
  const book = current.value;
  const title = titles.value[book?.idx ?? 0]?.trimStart() ?? "";
  const lines = body.value.split(/\r?\n/);
  const epub = rich(book);
  if (!epub)
    return {
      title,
      volume: "",
      paragraphs: [],
      plain:
        lines[0].trim() === title
          ? lines.slice(1).join("\n").replace(/^\n+/, "")
          : body.value,
    };
  // Match the complete heading across breaks before separating any decorative text.
  const key = title.replace(/\s/g, "");
  let volume = "",
    start = 0;
  outer: for (let i = 0; i < Math.min(4, lines.length); i++) {
    const prefix = lines.slice(0, i).join("");
    if (prefix.length > 10 || (i > 0 && !/^第.+[章回]/.test(title))) break;
    let candidate = "";
    for (let j = i; j < Math.min(i + 4, lines.length); j++) {
      candidate += lines[j].replace(/\s/g, "");
      if (candidate === key) {
        volume = prefix;
        start = j + 1;
        break outer;
      }
      if (!key.startsWith(candidate)) break;
    }
  }
  return {
    title: formatTitle(title),
    volume,
    paragraphs: lines.slice(start).reduce<string[]>((out, line) => {
      const isRow = (v: string) => /^[\ue007\ue008]/.test(v);
      if (isRow(line) && isRow(out.at(-1) ?? ""))
        out[out.length - 1] += "\n" + line;
      else out.push(line);
      return out;
    }, []),
    plain: "",
  };
});
const plate = computed(
  () =>
    page.value.paragraphs.length === 1 &&
    !!photos.value[page.value.paragraphs[0]],
);
type Folder = { id: number; name: string; books: number[] };
type Hit = { n: number; preview: string; count: number };
type Mark = {
  id: number;
  n: number;
  start: number;
  finish: number;
  quote: string;
  note: string;
};
const folders = ref<Folder[]>([]),
  shelf = ref(-1),
  folderModal = ref<{ id: number; name: string; remove: boolean }>(),
  sortMode = ref("recent");
const membership = computed(
  () =>
    new Map(
      folders.value.flatMap((f) => f.books.map((id) => [id, f.id] as const)),
    ),
);
const activeFolder = computed(() =>
  folders.value.find((f) => f.id === shelf.value),
);
const labelFor = (title: string) =>
  title.replace(/\s*[（(][^()（）]*z-lib[^()（）]*[）)]\s*$/i, "") || title;
function showShelf(id: number, isRecent = false) {
  recent.value = isRecent;
  shelf.value = id;
  query.value = "";
}
async function updateFolders() {
  folders.value = await invoke<Folder[]>("folders");
}
function folderEdit() {
  const form = folderModal.value;
  if (!form) return;
  run(async () => {
    await invoke("folder_edit", {
      id: form.id,
      name: form.remove ? "" : form.name.trim(),
    });
    await updateFolders();
    if (form.remove && shelf.value === form.id) showShelf(0);
    folderModal.value = undefined;
  });
}
function assign(book: number, event: Event) {
  const select = event.target as HTMLSelectElement;
  run(async () => {
    try {
      await invoke("assign", { book, folder: Number(select.value) });
      await updateFolders();
    } finally {
      select.value = String(membership.value.get(book) ?? 0);
    }
  });
}
const visible = computed(() => {
  const result = list.value.filter(
    (b) =>
      (!recent.value || b.updated) &&
      (shelf.value === -1 ||
        (membership.value.get(b.id) ?? 0) === shelf.value) &&
      b.title.toLowerCase().includes(query.value.trim().toLowerCase()),
  );
  if (sortMode.value === "title")
    result.sort((a, b) => a.title.localeCompare(b.title, "zh-CN"));
  if (sortMode.value === "new") result.sort((a, b) => b.id - a.id);
  return result;
});
const tools = ref<"find" | "notes" | "">(""),
  findBox = ref<HTMLInputElement>(),
  term = ref(""),
  searched = ref(""),
  hits = ref<Hit[]>([]),
  pendingSearch = ref(false),
  limit = ref(60);
const notes = ref<Mark[]>([]),
  draft = ref<Mark>(),
  selection = ref<Mark>(),
  deleteId = ref(0),
  filterNotes = ref("all");
const filteredNotes = computed(() =>
  notes.value.filter(
    (m) =>
      filterNotes.value === "all" ||
      (filterNotes.value === "book"
        ? m.start === m.finish
        : m.start !== m.finish),
  ),
);
const totalHits = computed(() => hits.value.reduce((a, h) => a + h.count, 0));
let requestId = 0;
const matches = ref<number[]>([]),
  hitIndex = ref(-1);
function openTools(which: "find" | "notes") {
  menu.value = focus.value = settings.value = false;
  tools.value = which;
  paint();
  if (which === "find")
    nextTick(() => {
      findBox.value?.focus();
      findBox.value?.select();
    });
}
function closeTools() {
  tools.value = "";
  paint();
}
async function searchBook() {
  if (!current.value || !term.value.trim() || pendingSearch.value) return;
  const seq = ++requestId,
    value = term.value.trim();
  pendingSearch.value = true;
  try {
    const data = await invoke<Hit[]>("search_text", {
      book: current.value.id,
      term: value,
    });
    if (seq !== requestId) return;
    limit.value = 60;
    searched.value = value;
    hits.value = data;
    paint();
  } catch (e) {
    if (seq === requestId) error.value = String(e);
  } finally {
    if (seq === requestId) pendingSearch.value = false;
  }
}
function rangeFor(start: number, finish: number) {
  const r = document.createRange();
  let lo = 0,
    hi = spans.length;
  while (lo < hi) {
    const mid = (lo + hi) >> 1;
    if (spans[mid].start <= start) lo = mid + 1;
    else hi = mid;
  }
  for (let i = Math.max(0, lo - 1); i < spans.length; i++) {
    const span = spans[i];
    const end = span.start + span.node.length;
    if (span.start <= start && start < end)
      r.setStart(span.node, start - span.start);
    if (span.start < finish && finish <= end) {
      r.setEnd(span.node, finish - span.start);
      return r;
    }
  }
}
function paint() {
  const registry = CSS.highlights;
  registry?.delete("ink");
  registry?.delete("found");
  registry?.delete("chosen");
  matches.value = [];
  hitIndex.value = -1;
  if (!paper.value || !current.value || !registry) return;
  const ink = new Highlight(),
    found = new Highlight();
  for (const m of notes.value) {
    const base = pageOffsets.get(m.n);
    if (base === undefined || m.start === m.finish) continue;
    const range = rangeFor(base + m.start, base + m.finish);
    if (range) ink.add(range);
  }
  if (tools.value === "find" && searched.value) {
    const esc = searched.value.replace(/[.*+?^\x24{}()|[\]\\]/g, "\\$&");
    const pattern = new RegExp(esc, "giu");
    // Match across inline runs, never across paragraphs or PDF pages.
    let group: Element | null = null,
      text = "",
      offset = 0;
    function flush() {
      for (const match of text.matchAll(pattern)) {
        const start = offset + match.index;
        const r = rangeFor(start, start + match[0].length);
        if (r) {
          found.add(r);
          matches.value.push(start);
        }
      }
    }
    for (const span of spans) {
      const parent =
        span.node.parentElement?.closest(
          "p,h1,.plain > div,.volume,.tableRow,.pdfSheet,figure",
        ) ?? null;
      if (parent !== group) {
        flush();
        text = "";
        group = parent;
        offset = span.start;
      }
      text += span.node.data;
    }
    flush();
  }
  registry.set("ink", ink);
  registry.set("found", found);
}
function selectHit(i: number) {
  if (!matches.value.length) return;
  const k =
    i < 0 ? matches.value.length - 1 : Math.min(matches.value.length - 1, i);
  hitIndex.value = k;
  const start = matches.value[k];
  const r = rangeFor(start, start + searched.value.length);
  if (r) CSS.highlights.set("chosen", new Highlight(r));
  goOffset(start);
}
function goOffset(start: number) {
  if (!current.value) return;
  current.value.pos = Math.min(1, (start + 0.1) / Math.max(1, length));
  restore();
  if (fixed.value && pdfZoom.value > 1)
    rangeFor(start, start + 1)?.startContainer.parentElement?.scrollIntoView({
      block: "center",
      inline: "center",
    });
  remember();
}
function navigateTo(n: number, offset?: number, match?: number) {
  const b = current.value;
  if (!b || busy.value) return;
  previous.value = { idx: b.idx, pos: b.pos };
  read(b, n, 0, offset, match);
}
function nextMatch(d: number) {
  if (!current.value || !hits.value.length || busy.value) return;
  const n = current.value.idx + (d > 0 ? pdfCount.value - 1 : 0);
  const next = hitIndex.value + d;
  if (
    matches.value.length &&
    (hitIndex.value === -1 || (next >= 0 && next < matches.value.length))
  ) {
    selectHit(hitIndex.value === -1 ? (d === 1 ? 0 : -1) : next);
    return;
  }
  const order = d > 0 ? hits.value : [...hits.value].reverse();
  const target = (order.find((h) => d * (h.n - n) > 0) ?? order[0]).n;
  navigateTo(
    d < 0 && fixed.value && prefs.dual ? Math.max(0, target - 1) : target,
    undefined,
    d === 1 ? 0 : -1,
  );
}
function capture() {
  const sel = window.getSelection(),
    el = paper.value,
    b = current.value;
  selection.value = undefined;
  if (
    !b ||
    !el ||
    !sel?.rangeCount ||
    sel.isCollapsed ||
    !el.contains(sel.anchorNode) ||
    !el.contains(sel.focusNode)
  )
    return;
  const range = sel.getRangeAt(0);
  const before = range.cloneRange();
  const sheet = (node: Node) =>
    (node.nodeType === 1
      ? (node as Element)
      : node.parentElement
    )?.closest<HTMLElement>(".pdfSheet");
  const container = fixed.value ? sheet(range.startContainer) : el;
  if (!container || (fixed.value && container !== sheet(range.endContainer)))
    return;
  before.selectNodeContents(container);
  before.setEnd(range.startContainer, range.startOffset);
  const quote = range.toString();
  if (!quote.trim()) return;
  selection.value = {
    id: 0,
    n: Number(container.dataset.page ?? b.idx),
    start: before.toString().length,
    finish: before.toString().length + quote.length,
    quote,
    note: "",
  };
}
function bookmark() {
  const b = current.value;
  if (!b || busy.value) return;
  const start = Math.floor(anchor(leaf.value) * length);
  const existing = notes.value.find(
    (m) => m.n === b.idx && m.start === start && m.finish === start,
  );
  if (existing) {
    openTools("notes");
    filterNotes.value = "book";
    return;
  }
  const quote = spans
    .map((s) => s.node.data)
    .join("")
    .slice(start, start + 48);
  persist({
    id: 0,
    n: b.idx,
    start,
    finish: start,
    quote: quote || page.value.title,
    note: "",
  });
}
async function loadNotes(book: number) {
  notes.value = await invoke<Mark[]>("marks", { book });
}
function persist(m: Mark, remove = false) {
  const b = current.value;
  if (!b) return;
  run(async () => {
    await invoke(remove ? "delete_mark" : "put_mark", { book: b.id, ...m });
    await loadNotes(b.id);
    draft.value = selection.value = undefined;
    deleteId.value = 0;
    window.getSelection()?.removeAllRanges();
    paint();
    if (!remove && m.start === m.finish && !m.id) {
      filterNotes.value = "book";
      openTools("notes");
    }
  });
}
function editNote(m: Mark) {
  draft.value = { ...m };
  selection.value = undefined;
  window.getSelection()?.removeAllRanges();
}
const pagesAcross = ref(1),
  realPages = ref(1);
const displayPages = computed(() => {
  const a = leaf.value * pagesAcross.value + 1;
  return pagesAcross.value === 2 && a < realPages.value
    ? a + "–" + (a + 1)
    : String(a);
});
const progress = (b: Book) => {
  const pct = ((b.idx + b.pos) * 100) / b.count;
  return pct > 0 && pct < 1
    ? "<1%"
    : pct >= 99.5 && pct < 100
      ? ">99%"
      : Math.round(pct) + "%";
};
function titleParts(value: string) {
  const label = labelFor(value);
  const author = label.match(/^(.+?)\s+[（(]([^()（）]{1,22})[)）]$/);
  return { name: author?.[1] ?? label, author: author?.[2] ?? "" };
}
const runningTitle = computed(
  () =>
    current.value?.title.replace(
      /\s*[（(][^()（）]*z-lib[^()（）]*[）)]\s*$/i,
      "",
    ) || current.value?.title,
);
function toggleFocus() {
  settings.value = false;
  closeTools();
  selection.value = undefined;
  focus.value = !focus.value;
}
const directory = ref<InstanceType<typeof ReaderDirectory>>();
const previous = ref<{ idx: number; pos: number }>();
const directoryTitles = computed(() =>
  rich(current.value) ? titles.value.map(formatTitle) : titles.value,
);
function jump(n: number) {
  const b = current.value;
  if (!b || busy.value) return;
  if (b.idx !== n || b.pos !== 0) previous.value = { idx: b.idx, pos: b.pos };
  read(b, n, 0);
}
function backToReading() {
  const b = current.value,
    target = previous.value;
  if (!b || !target || busy.value) return;
  previous.value = undefined;
  read(b, target.idx, target.pos);
}
const delayedBusy = ref(false);
async function run(fn: () => Promise<void>) {
  if (busy.value) return;
  busy.value = true;
  const noticeTimer = window.setTimeout(() => (delayedBusy.value = true), 260);
  error.value = "";
  try {
    await fn();
  } catch (e) {
    error.value = String(e);
  } finally {
    clearTimeout(noticeTimer);
    delayedBusy.value = false;
    busy.value = false;
  }
}
const covers = ref<Record<number, string>>({});
function clearCover(id: number) {
  if (covers.value[id]) URL.revokeObjectURL(covers.value[id]);
  delete covers.value[id];
}
async function loadCover(id: number) {
  const data = await invoke<ArrayBuffer>("cover", { id });
  if (!list.value.some((b) => b.id === id)) return;
  clearCover(id);
  const first = new Uint8Array(data)[0];
  covers.value[id] = URL.createObjectURL(
    new Blob([data], {
      type:
        first === 137
          ? "image/png"
          : first === 255
            ? "image/jpeg"
            : "image/webp",
    }),
  );
}
function chooseCover(e: Event, id: number) {
  const input = e.target as HTMLInputElement;
  const file = input.files?.[0];
  input.value = "";
  if (!file) return;
  run(async () => {
    if (file.size > 12 * 1024 * 1024) throw "封面图片不能超过 12 MB";
    const test = await createImageBitmap(file);
    test.close();
    await invoke("set_cover", await file.arrayBuffer(), {
      headers: { "x-book-id": String(id) },
    });
    await loadCover(id);
  });
}
async function refresh() {
  list.value = await invoke<Book[]>("books");
  await updateFolders();
  for (const id of Object.keys(covers.value).map(Number))
    if (!list.value.some((b) => b.id === id)) clearCover(id);
  for (const b of list.value)
    if (b.has_cover && !covers.value[b.id])
      loadCover(b.id).catch(() => clearCover(b.id));
}
const manageLibrary = ref(false);
function transfer(action: "legacy" | "backup" | "restore") {
  run(async () => {
    const result = await invoke<string>("library_transfer", { action });
    if (!result) return;
    if (action !== "backup") {
      chapters.clear();
      await refresh();
      showShelf(-1);
      void resumeIndexes();
    }
    manageLibrary.value = false;
    error.value = result;
  });
}
const indexing = ref<Record<number, string>>({});
async function resumeIndexes() {
  try {
    const queue = await invoke<[number, number][]>("pdf_pending");
    for (const [id, start] of queue) {
      if (indexing.value[id]) continue;
      indexing.value[id] = "准备中";
      try {
        const engine = await import("./pdf");
        await engine.indexPDF(
          id,
          start,
          (status) => (indexing.value[id] = status),
        );
      } catch (e) {
        if (list.value.some((b) => b.id === id))
          error.value = "PDF 索引暂停，下次启动将重试 · " + String(e);
      } finally {
        delete indexing.value[id];
      }
    }
  } catch (e) {
    error.value = String(e);
  }
}
const chooser = ref<HTMLInputElement>();
const importing = ref("");
function add() {
  chooser.value?.click();
}
function selected() {
  const files = Array.from(chooser.value?.files ?? []);
  if (chooser.value) chooser.value.value = "";
  importFiles(files);
}
async function transferBook(file: File) {
  const chunk = 1024 * 1024;
  try {
    for (let i = 0; i < file.size; i += chunk) {
      importing.value =
        "正在读取 " +
        file.name +
        " · " +
        Math.floor((i * 100) / file.size) +
        "%";
      await invoke("book_chunk", await file.slice(i, i + chunk).arrayBuffer(), {
        headers: { "x-offset": String(i), "x-length": String(file.size) },
      });
    }
    importing.value = "正在解析 " + file.name;
    await invoke("finish_book", { name: file.name, size: file.size });
  } catch (e) {
    await invoke("finish_book", { name: "", size: 0 });
    throw e;
  }
}
function importFiles(files: File[]) {
  if (!files.length) return;
  run(async () => {
    const failures: string[] = [];
    let imported = 0;
    try {
      for (const file of files) {
        importing.value = "正在导入 " + file.name;
        try {
          if (!/\.(txt|epub|mobi|azw3|pdf|fb2|rtf)$/i.test(file.name))
            throw "支持 TXT、EPUB、MOBI、AZW3、PDF、FB2 和 RTF";
          if (!file.size) throw "文件为空";
          if (/\.pdf$/i.test(file.name)) {
            const engine = await import("./pdf");
            await engine.importPDF(file, (msg) => (importing.value = msg));
          } else if (
            file.size >= 8 * 1024 * 1024 &&
            /\.(epub|txt)$/i.test(file.name)
          ) {
            await transferBook(file);
          } else
            await invoke(
              "import_book",
              await prepare(file, (msg) => (importing.value = msg)),
              {
                headers: { "x-book-name": encodeURIComponent(file.name) },
              },
            );
          imported++;
        } catch (e) {
          failures.push(file.name + " · " + String(e));
        }
      }
      await refresh();
      query.value = "";
      recent.value = false;
      shelf.value = -1;
      error.value = failures.join("，");
      if (files.some((f) => /\.pdf$/i.test(f.name))) void resumeIndexes();
    } finally {
      importing.value = "";
    }
    if (imported === 1 && files.length === 1 && list.value.length) {
      const book = list.value.reduce((a, b) => (a.id > b.id ? a : b));
      setTimeout(() => read(book), 0);
    }
  });
}
function remove() {
  run(async () => {
    await invoke("remove", { id: pending.value!.id });
    pending.value = undefined;
    await refresh();
  });
}

function remember() {
  const b = current.value;
  if (b)
    return invoke("save", { id: b.id, n: b.idx, pos: b.pos }).catch(
      (e) => (error.value = String(e)),
    );
}
const leaf = ref(0),
  total = ref(1);
let step = 0,
  length = 0;
let spans: { node: Text; start: number }[] = [];
const pageOffsets = new Map<number, number>();
function indexText(el: HTMLElement) {
  pageOffsets.clear();
  pageOffsets.set(current.value!.idx, 0);
  const walker = document.createTreeWalker(el, NodeFilter.SHOW_TEXT);
  spans = [];
  length = 0;
  while (walker.nextNode()) {
    const node = walker.currentNode as Text;
    if (fixed.value) {
      const n = Number(
        node.parentElement?.closest<HTMLElement>(".pdfSheet")?.dataset.page,
      );
      if (!pageOffsets.has(n)) pageOffsets.set(n, length);
    }
    if (node.length) spans.push({ node, start: length });
    length += node.length;
  }
}
// Locate a character in the browser's actual column layout.
function columnAt(offset: number) {
  const el = paper.value!;
  let lo = 0,
    hi = spans.length;
  while (lo + 1 < hi) {
    const mid = (lo + hi) >> 1;
    if (spans[mid].start <= offset) lo = mid;
    else hi = mid;
  }
  const span = spans[lo];
  if (!span) return 0;
  const r = document.createRange();
  r.setStart(span.node, offset - span.start);
  r.setEnd(span.node, offset - span.start + 1);
  const x =
    r.getBoundingClientRect().left -
    el.getBoundingClientRect().left +
    el.scrollLeft;
  return Math.max(0, Math.floor((x + 20) / step));
}
// Keep a small text-only cache. Decoded pictures live only for the active chapter.
const chapters = new Map<number, Promise<string>>();
function chapter(id: number, n: number) {
  let pending = chapters.get(n);
  if (!pending) {
    const request = invoke<string>("part", { id, n });
    chapters.set(n, request);
    request.catch(() => {
      if (chapters.get(n) === request) chapters.delete(n);
    });
    pending = request;
  }
  return pending;
}
function preload(b: Book) {
  for (const n of chapters.keys())
    if (Math.abs(n - b.idx) > 1) chapters.delete(n);
  for (const n of [b.idx + 1, b.idx - 1])
    if (n >= 0 && n < b.count) chapter(b.id, n);
}
const anchors = new Map<number, number>();
let animation = 0;
function stopSlide() {
  cancelAnimationFrame(animation);
  animation = 0;
}
function slideTo(el: HTMLElement, x: number) {
  const interrupted = !!animation;
  stopSlide();
  const start = el.scrollLeft;
  if (
    interrupted ||
    !prefs.animate ||
    matchMedia("(prefers-reduced-motion: reduce)").matches
  ) {
    el.scrollLeft = x;
    return;
  }
  const began = performance.now();
  function draw(now: number) {
    const t = Math.max(0, Math.min(1, (now - began) / 155));
    el.scrollLeft = start + (x - start) * (1 - (1 - t) ** 3);
    animation = t < 1 ? requestAnimationFrame(draw) : 0;
  }
  animation = requestAnimationFrame(draw);
}
// WebView2 can resolve the page height after the header/footer visibility changes.
const pageSize = new ResizeObserver(() => {
  if (!switching && paper.value) restore();
});
watch(
  paper,
  (el) => {
    pageSize.disconnect();
    if (el) pageSize.observe(el);
  },
  { flush: "post" },
);
function restore() {
  stopSlide();
  anchors.clear();
  const el = paper.value,
    b = current.value;
  if (!el || !b) return;
  step = el.getBoundingClientRect().width + 40;
  if (fixed.value) {
    total.value = realPages.value = pagesAcross.value = 1;
    leaf.value = 0;
    el.scrollLeft = 0;
    el.style.setProperty("--extent", "0px");
    if (pdfHost.value) pdfEngine?.fit(pdfHost.value, pdfZoom.value);
    return;
  }
  const paperBody = el.querySelector("article")!;
  pagesAcross.value = Number(getComputedStyle(paperBody).columnCount) || 1;
  const pitch = step / pagesAcross.value;
  const last = spans.at(-1);
  let lastPage = 1;
  if (last) {
    const r = new Range();
    r.setStart(last.node, last.node.length - 1);
    r.setEnd(last.node, last.node.length);
    lastPage =
      1 +
      Math.floor(
        (r.getBoundingClientRect().left -
          el.getBoundingClientRect().left +
          el.scrollLeft +
          20) /
          pitch,
      );
  }
  realPages.value = Math.max(
    1,
    lastPage,
    Math.round((paperBody.scrollWidth + 40) / pitch),
  );
  if (pagesAcross.value === 2 && realPages.value === 2 && lastPage === 1)
    realPages.value = 1;
  total.value = Math.ceil(realPages.value / pagesAcross.value);
  el.style.setProperty(
    "--extent",
    Math.max(
      0,
      (total.value - 1) * step + el.getBoundingClientRect().width - 1,
    ) + "px",
  );
  leaf.value =
    b.pos >= 1
      ? total.value - 1
      : Math.min(total.value - 1, columnAt(Math.floor(b.pos * length)));
  el.scrollTo({ left: leaf.value * step, behavior: "instant" });
}
// Resolve the first character once per page, invalidated on reflow.
function anchor(target: number) {
  if (!target || !length) return 0;
  const known = anchors.get(target);
  if (known !== undefined) return known;
  let lo = 0,
    hi = length;
  while (lo < hi) {
    const mid = (lo + hi) >> 1;
    if (columnAt(mid) < target) lo = mid + 1;
    else hi = mid;
  }
  const pos = Math.min(1, (lo + 0.5) / length);
  anchors.set(target, pos);
  return pos;
}
let switching = false;
const turns: number[] = [];
function flip(d: number) {
  const b = current.value,
    el = paper.value;
  if (!b || !el || viewer.value || draft.value) return;
  deleteId.value = 0;
  selection.value = undefined;
  window.getSelection()?.removeAllRanges();
  if (switching) {
    if (turns.length < 16) turns.push(d);
    return;
  }
  if (busy.value) return;
  const target = leaf.value + d;
  if (target < 0 || target >= total.value) {
    if (fixed.value) {
      const next = b.idx + d * (prefs.dual ? 2 : 1);
      if (next < b.count && (b.idx > 0 || d > 0)) read(b, Math.max(0, next), 0);
    } else read(b, b.idx + d, d < 0 ? 1 : 0);
    return;
  }
  b.pos = anchor(target);
  leaf.value = target;
  slideTo(el, target * step);
  remember();
}
let lastWheel = 0;
function wheel(e: WheelEvent) {
  if (fixed.value && e.ctrlKey) {
    e.preventDefault();
    magnify(e.deltaY < 0 ? 0.25 : -0.25);
    return;
  }
  if (e.ctrlKey || draft.value || (fixed.value && pdfZoom.value > 1)) return;
  e.preventDefault();
  const delta = Math.abs(e.deltaX) > Math.abs(e.deltaY) ? e.deltaX : e.deltaY;
  if (Math.abs(delta) < 3) return;
  const now = performance.now(),
    elapsed = now - lastWheel;
  lastWheel = now;
  if (
    elapsed > 145 ||
    (e.deltaMode === 0 && Math.abs(delta) >= 90 && elapsed > 55)
  )
    flip(Math.sign(delta));
}
let touchX = 0;
function swipe(e: TouchEvent) {
  const dx = e.changedTouches[0].clientX - touchX;
  if (Math.abs(dx) > 48) flip(dx < 0 ? 1 : -1);
}
watch(
  () => [
    prefs.dual,
    tools.value,
    prefs.size,
    prefs.font,
    prefs.gap,
    prefs.width,
    prefs.line,
    menu.value,
    focus.value,
  ],
  restore,
  { flush: "post" },
);
function read(
  b: Book,
  n = b.idx,
  pos = b.pos,
  offset?: number,
  match?: number,
) {
  if (busy.value || n < 0 || n >= b.count) return;
  deleteId.value = 0;
  switching = true;
  stopSlide();
  let ready = false;
  run(async () => {
    const id = b.id;
    if (!current.value) {
      chapters.clear();
      await loadNotes(id);
    }
    selection.value = undefined;
    const names = current.value
      ? titles.value
      : await invoke<string[]>("toc", { id });
    const text = b.encoding === "PDF" ? "" : await chapter(id, n);

    const urls = rich(b) ? await illustrations(id, text) : {};
    releasePhotos();
    photos.value = urls;
    titles.value = names;
    body.value = rich(b) ? text.trim() : text.trimEnd().replace(/^[\r\n]+/, "");
    current.value = b;
    b.idx = n;
    b.pos = pos;
    settings.value = false;
    await nextTick();
    await Promise.all(
      Array.from(paper.value!.querySelectorAll("img")).map((img) =>
        img.decode().catch(() => {
          error.value = "图片解码失败";
        }),
      ),
    );
    if (fixed.value && pdfHost.value) {
      pdfEngine ??= await import("./pdf");
      await pdfEngine.draw(
        pdfHost.value,
        b.id,
        n,
        pdfCount.value,
        pdfZoom.value,
      );
    }
    indexText(paper.value!);
    restore();
    paint();
    if (offset !== undefined) goOffset(offset);
    if (match !== undefined) selectHit(match);
    ready = true;
    if (!fixed.value) preload(b);
    remember();
  }).finally(() => {
    switching = false;
    if (!ready) {
      turns.length = 0;
      restore();
      return;
    }
    while (turns.length && !switching) flip(turns.shift()!);
  });
}
function home() {
  run(async () => {
    stopSlide();
    await remember();
    await refresh();
    chapters.clear();
    anchors.clear();
    releasePhotos();
    pdfEngine?.release();
    pdfZoom.value = 1;
    previous.value = undefined;
    requestId++;
    pendingSearch.value = false;
    term.value = searched.value = tools.value = "";
    hits.value = [];
    notes.value = [];
    filterNotes.value = "all";
    selection.value = undefined;
    current.value = undefined;
    paint();
    focus.value = menu.value = settings.value = false;
    body.value = "";
    spans = [];
  });
}
function key(e: KeyboardEvent) {
  if (footnote.value || manageLibrary.value) {
    if (e.key === "Escape") {
      footnote.value = "";
      manageLibrary.value = false;
    }
    return;
  }
  if (viewer.value) {
    if (e.key === "Escape") viewer.value = "";
    return;
  }
  if (!current.value) return;
  if (draft.value) {
    if (e.key === "Escape") draft.value = undefined;
    return;
  }
  if (e.key === "F3" && tools.value === "find") {
    e.preventDefault();
    nextMatch(e.shiftKey ? -1 : 1);
    return;
  }
  if (e.ctrlKey && e.code === "KeyF") {
    e.preventDefault();
    openTools("find");
    return;
  }
  if (e.ctrlKey && e.code === "KeyD") {
    e.preventDefault();
    bookmark();
    return;
  }
  if (e.ctrlKey && e.code === "KeyG") {
    closeTools();
    e.preventDefault();
    focus.value = settings.value = false;
    menu.value = true;
    nextTick(() => directory.value?.search());
    return;
  }
  if (e.altKey && e.key === "ArrowLeft" && previous.value) {
    e.preventDefault();
    backToReading();
    return;
  }
  if (e.key === "Escape") {
    if (selection.value) selection.value = undefined;
    else if (settings.value) settings.value = false;
    else if (tools.value) closeTools();
    else if (focus.value) toggleFocus();
    else menu.value = false;
    return;
  }
  if (e.key === "F11") {
    e.preventDefault();
    if (!e.repeat) toggleFocus();
    return;
  }
  if (
    e.target instanceof HTMLInputElement ||
    e.ctrlKey ||
    e.metaKey ||
    e.altKey
  )
    return;
  const d = ["ArrowLeft", "PageUp"].includes(e.key)
    ? -1
    : ["ArrowRight", "PageDown", " "].includes(e.key)
      ? 1
      : 0;
  if (d) {
    e.preventDefault();
    flip(d);
  }
}
onMounted(() => {
  run(refresh).then(resumeIndexes);
  window.addEventListener("keydown", key);

  window.addEventListener("blur", remember);
  window.addEventListener("beforeunload", remember);
});
</script>
<template>
  <main
    v-if="!current"
    @dragover.prevent
    @drop.prevent="importFiles(Array.from($event.dataTransfer?.files ?? []))"
  >
    <input
      hidden
      type="file"
      accept=".txt,.epub,.mobi,.azw3,.pdf,.fb2,.rtf"
      multiple
      ref="chooser"
      @change="selected"
    />
    <aside>
      <h2><img src="./mark.svg" width="38" />墨页</h2>
      <button :class="{ on: !recent && shelf === -1 }" @click="showShelf(-1)">
        <Library />我的书架
      </button>
      <button :class="{ on: recent }" @click="showShelf(-1, true)">
        <Clock3 />最近阅读
      </button>
      <div class="folderHeading">
        我的分类<button
          title="新建分类"
          @click="folderModal = { id: 0, name: '', remove: false }"
        >
          <FolderPlus />
        </button>
      </div>
      <button :class="{ on: shelf === 0 }" @click="showShelf(0)">
        <FolderOpen />未分类<em>{{ list.length - membership.size }}</em>
      </button>
      <button
        v-for="f in folders"
        :key="f.id"
        :class="{ on: shelf === f.id }"
        @click="showShelf(f.id)"
      >
        <FolderOpen /><span>{{ f.name }}</span
        ><em>{{ f.books.length }}</em>
      </button>
      <button @click="manageLibrary = true" :disabled="busy">
        <Settings2 />书架管理
      </button>
      <small>INKLEAF　/　0.1.1</small>
    </aside>
    <section>
      <header>
        <label><Search /><input placeholder="搜索书名" v-model="query" /></label
        ><button class="primary" @click="add" :disabled="busy">
          <Plus />导入小说
        </button>
      </header>
      <div v-if="!list.length" class="empty">
        <div class="art">
          <BookOpen :size="80" :stroke-width="1.2" /><Leaf :size="32" />
        </div>
        <h1>从一本书开始</h1>
        <p>支持 TXT、EPUB、MOBI、AZW3、PDF、FB2 和 RTF</p>
        <button class="primary" @click="add" :disabled="busy">
          <Upload />选择文件
        </button>
        <small>可直接拖入本地文件 · 支持多选</small>
      </div>
      <template v-else>
        <button
          class="hero"
          v-if="!query && shelf === -1 && list[0]?.updated"
          @click="read(list[0])"
        >
          <div>
            <small>继续阅读</small>
            <h1>{{ labelFor(list[0].title) }}</h1>
            第 {{ list[0].idx + 1 }}
            {{ list[0].encoding === "PDF" ? "页" : "节" }}　·　{{
              progress(list[0])
            }}
          </div>
          <img v-if="covers[list[0].id]" :src="covers[list[0].id]" alt="" />
          <BookOpen v-else :size="86" :stroke-width="1" />
        </button>
        <h2>
          {{
            recent
              ? "最近阅读"
              : shelf === 0
                ? "未分类"
                : activeFolder?.name || "全部书籍"
          }}
          <small>{{ visible.length }}</small>
          <template v-if="activeFolder">
            <button
              title="重命名分类"
              @click="
                folderModal = {
                  id: activeFolder.id,
                  name: activeFolder.name,
                  remove: false,
                }
              "
            >
              <Pencil />
            </button>
            <button
              title="删除分类"
              @click="
                folderModal = {
                  id: activeFolder.id,
                  name: activeFolder.name,
                  remove: true,
                }
              "
            >
              <Trash2 /></button
          ></template>
          <select class="sort" v-model="sortMode" aria-label="排序">
            <option value="recent">最近阅读优先</option>
            <option value="new">最近导入优先</option>
            <option value="title">按书名排序</option>
          </select>
        </h2>
        <p v-if="!visible.length">
          {{
            query
              ? "没有匹配的书籍"
              : shelf >= 0
                ? "此分类还没有书，可在我的书架中为书籍选择分类。"
                : "打开一本书后，它会出现在这里。"
          }}
        </p>
        <div class="grid">
          <div v-for="b in visible" :key="b.id" class="book">
            <button @click="read(b)" :title="b.title">
              <div class="cover" :class="'tone' + (b.id % 5)">
                <img
                  v-if="covers[b.id]"
                  :src="covers[b.id]"
                  alt=""
                  @error="clearCover(b.id)"
                />
                <template v-else
                  ><strong>{{ labelFor(b.title) }}</strong
                  ><Leaf
                /></template>
              </div>
              <b class="shelfTitle">{{ titleParts(b.title).name }}</b>
              <span class="byline">{{
                titleParts(b.title).author || b.encoding
              }}</span>
              <span class="bookProgress"
                ><i
                  :style="{ width: ((b.idx + b.pos) * 100) / b.count + '%' }"
                ></i
              ></span>
              <small
                >{{ b.updated ? progress(b) : "未读" }} · {{ b.count }}
                {{ b.encoding === "PDF" ? "页" : "节" }}</small
              >
            </button>
            <label class="changeCover" title="更换封面"
              ><ImagePlus :size="16" /><input
                hidden
                type="file"
                accept="image/png,image/jpeg,image/webp"
                @change="chooseCover($event, b.id)"
            /></label>
            <select
              class="shelfPick"
              :aria-label="'分类 ' + b.title"
              :value="membership.get(b.id) ?? 0"
              @change="assign(b.id, $event)"
            >
              <option value="0">未分类</option>
              <option v-for="f in folders" :key="f.id" :value="f.id">
                {{ f.name }}
              </option>
            </select>
            <button class="trash" title="移出书架" @click="pending = b">
              <Trash2 :size="16" />
            </button>
          </div>
        </div>
      </template>
    </section>
    <div class="shade" v-if="folderModal">
      <form
        class="dialog"
        @submit.prevent="folderEdit"
        @keydown.esc="folderModal = undefined"
      >
        <h3>
          {{
            folderModal.remove
              ? "删除分类"
              : folderModal.id
                ? "重命名分类"
                : "新建分类"
          }}
        </h3>
        <p v-if="folderModal.remove">
          删除「{{ folderModal.name }}」后，书籍会回到未分类，进度和笔记保留。
        </p>
        <input
          v-else
          placeholder="分类名称"
          v-model="folderModal.name"
          maxlength="32"
          required
        />
        <footer>
          <button type="button" @click="folderModal = undefined">取消</button
          ><button class="primary" :disabled="!folderModal.name.trim()">
            {{ folderModal.remove ? "删除分类" : "保存" }}
          </button>
        </footer>
      </form>
    </div>
    <div v-if="manageLibrary" class="shade" @click.self="manageLibrary = false">
      <div class="dialog archive" role="dialog" aria-label="书架管理">
        <h3>书架管理</h3>
        <p>备份包含书籍、图片、分类、阅读进度和标注。请妥善保管备份文件。</p>
        <button class="primary" :disabled="busy" @click="transfer('backup')">
          备份书架到文件
        </button>
        <p>
          合并只添加缺少的书籍。重复书籍保留当前版本和阅读记录，来源文件保持不变。
        </p>
        <button :disabled="busy" @click="transfer('legacy')">
          从旧版墨页迁移
        </button>
        <button :disabled="busy" @click="transfer('restore')">
          从备份合并恢复
        </button>
        <footer><button @click="manageLibrary = false">关闭</button></footer>
      </div>
    </div>
    <div v-if="pending" class="shade">
      <div class="dialog">
        <h3>移出《{{ pending.title }}》？</h3>
        <p>将删除本地副本、进度、书签和笔记，保留原文件。</p>
        <footer>
          <button @click="pending = undefined">取消</button
          ><button class="primary" @click="remove">移出</button>
        </footer>
      </div>
    </div>
  </main>
  <main v-else :class="['reader', 'theme' + prefs.theme, { immersive: focus }]">
    <header v-show="!focus">
      <div class="tools">
        <button @click="home"><ArrowLeft />书架</button>
        <button
          title="目录与章节搜索 (Ctrl+G)"
          :aria-pressed="menu"
          @click="
            closeTools();
            menu = !menu;
            settings = false;
          "
        >
          <List />目录
        </button>
      </div>
      <div class="running" :title="current.title">
        <span>{{ runningTitle }}</span><i></i><b>{{ page.title }}</b>
      </div>
      <div class="tools end">
        <button
          title="全文搜索 (Ctrl+F)"
          :aria-pressed="tools === 'find'"
          @click="tools === 'find' ? closeTools() : openTools('find')"
        >
          <Search />
        </button>
        <button title="添加书签 (Ctrl+D)" @click="bookmark">
          <Bookmark />
        </button>
        <button
          title="书签与笔记"
          :aria-pressed="tools === 'notes'"
          @click="
            tools === 'notes' ? closeTools() : openTools('notes');
            filterNotes = 'all';
          "
        >
          <NotebookPen />
        </button>
        <button
          :disabled="busy"
          title="双页阅读"
          :aria-pressed="prefs.dual"
          @click="toggleSpread"
        >
          <Columns2 />
        </button>
        <div v-if="fixed" class="pdfZoom">
          <button title="缩小" @click="magnify(-0.25)" :disabled="pdfZoom <= 1">
            −
          </button>
          <button title="适合窗口" @click="magnify(0)">
            {{ Math.round(pdfZoom * 100) }}%
          </button>
          <button title="放大" @click="magnify(0.25)" :disabled="pdfZoom >= 3">
            ＋
          </button>
        </div>
        <button
          v-if="!fixed"
          title="排版"
          :aria-pressed="settings"
          @click="settings = !settings"
        >
          <Settings2 />排版
        </button>
        <button
          title="沉浸阅读 (F11)"
          aria-label="沉浸阅读"
          @click="toggleFocus"
        >
          <Expand />
        </button>
      </div>
    </header>
    <button
      v-if="focus"
      class="leave"
      title="退出沉浸阅读 (Esc)"
      aria-label="退出沉浸阅读"
      @click="toggleFocus"
    >
      <Minimize />
    </button>
    <div class="middle">
      <div class="drawer" v-if="tools && !focus">
        <div class="drawerTitle">
          <strong>{{
            tools === "find" ? "全文搜索" : "书签与笔记"
          }}</strong><button @click="closeTools" title="关闭侧栏"><X /></button>
        </div>
        <template v-if="tools === 'find'">
          <small v-if="indexing[current.id]"
            >PDF 索引 {{ indexing[current.id] }}，目前仅搜索已处理页</small
          >
          <form @submit.prevent="searchBook">
            <input
              placeholder="搜索本书正文"
              title="回车搜索，F3 下一处，Shift+F3 上一处"
              ref="findBox"
              v-model="term"
              maxlength="100"
            /><button title="搜索" :disabled="!term.trim() || pendingSearch">
              <Search />
            </button>
          </form>
          <div class="summaryLine" v-if="searched || pendingSearch">
            <small>{{
              pendingSearch
                ? "搜索中…"
                : totalHits + " 处 · " + hits.length + " 节"
            }}</small><button
              title="上一处"
              @click="nextMatch(-1)"
              :disabled="!hits.length"
            >
              <ChevronLeft /></button
            ><button
              title="下一处"
              :disabled="!hits.length"
              @click="nextMatch(1)"
            >
              <ChevronRight />
            </button>
          </div>
          <div class="items">
            <p v-if="!hits.length && !pendingSearch">
              {{
                searched ? "没有找到匹配内容" : "输入关键词，按回车搜索全书。"
              }}
            </p>
            <button
              class="hit"
              :class="{ activeChapter: h.n === current.idx }"
              v-for="h in hits.slice(0, limit)"
              :key="h.n"
              @click="navigateTo(h.n, undefined, 0)"
            >
              <b>{{ directoryTitles[h.n] }}</b><small>{{ h.preview }}</small
              ><em
                >{{
                  h.n === current.idx && hitIndex >= 0
                    ? hitIndex + 1 + " / "
                    : ""
                }}{{ h.count }} 处</em
              >
            </button>
            <button v-if="hits.length > limit" @click="limit += 60">
              更多结果
            </button>
          </div></template
        >
        <template v-else>
          <div class="tabs">
            <button
              v-for="(name, id) in { all: '全部', book: '书签', ink: '划线' }"
              :key="id"
              :aria-pressed="filterNotes === id"
              @click="filterNotes = id"
            >
              {{ name }}
            </button>
          </div>
          <div class="items">
            <p v-if="!filteredNotes.length">
              点页眉的书签图标收藏当前页，选中正文可以划线或写笔记。
            </p>
            <div class="markItem" v-for="m in filteredNotes" :key="m.id">
              <button class="hit" @click="navigateTo(m.n, m.start)">
                <b
                  >{{ m.start === m.finish ? "书签" : "划线" }} ·
                  {{ directoryTitles[m.n] }}</b
                ><small>{{ m.quote }}</small
                ><span v-if="m.note">{{ m.note }}</span>
              </button>
              <div class="tabs" v-if="deleteId === m.id">
                <button @click="deleteId = 0">取消</button
                ><button @click="persist(m, true)">确认删除</button>
              </div>
              <div class="tabs" v-else>
                <button title="编辑笔记" @click="editNote(m)"><Pencil /></button
                ><button title="删除标记" @click="deleteId = m.id">
                  <Trash2 />
                </button>
              </div>
            </div></div
        ></template>
        <button class="return" v-if="previous" @click="backToReading">
          返回跳转前的位置
        </button>
      </div>
      <ReaderDirectory
        v-if="menu && !focus"
        ref="directory"
        :titles="directoryTitles"
        :index="current.idx"
        :previous="previous?.idx"
        @jump="jump"
        @back="backToReading"
        @close="menu = false"
      />
      <div
        class="paper"
        @wheel="wheel"
        @touchstart="touchX = $event.touches[0].clientX"
        @touchend="swipe"
        @dblclick="toggleFocus"
        @click="settings = false"
      >
        <button
          class="edge left"
          aria-label="向左翻页"
          @click.stop="flip(-1)"
          @dblclick.stop
        >
          <ChevronLeft />
        </button>
        <div
          class="viewport"
          ref="paper"
          :class="{ spread: prefs.dual && !fixed, pdfView: fixed }"
          @mouseup="capture"
          @keyup="capture"
          :style="{
            maxWidth: fixed
              ? 'none'
              : (prefs.dual ? prefs.width * 2 + 40 : prefs.width) + 'px',
          }"
        >
          <div
            v-if="fixed"
            ref="pdfHost"
            class="pdfHost"
            :class="{ magnified: pdfZoom > 1 }"
          ></div>
          <article
            v-else
            @click="openFootnote"
            :style="{
              fontSize: prefs.size + 'px',
              fontFamily: fonts[prefs.font].family,
              '--gap': prefs.gap + 'em',

              lineHeight: prefs.line,
            }"
          >
            <div v-if="page.volume" class="volume">{{ page.volume }}</div>
            <h1 v-if="!plate">{{ page.title }}</h1>
            <template v-if="rich(current)">
              <template v-for="(line, i) in page.paragraphs" :key="i">
                <figure
                  v-if="photos[line]"
                  :class="{ plate }"
                  @click.stop="showImage(photos[line])"
                  @dblclick.stop
                >
                  <span>&#8203;</span
                  ><img :src="photos[line]" alt="书中插图" draggable="false" />
                </figure>
                <RichLine v-else :line="line" />
              </template>
            </template>
            <div v-else class="plain">
              <div v-for="(line, i) in page.plain.split(/\r?\n/)" :key="i">
                {{ line || " " }}
              </div>
            </div>
          </article>
        </div>
        <button
          class="edge right"
          aria-label="向右翻页"
          @click.stop="flip(1)"
          @dblclick.stop
        >
          <ChevronRight />
        </button>
      </div>
    </div>
    <footer v-show="!focus">
      <button :disabled="!current.idx && !leaf" @click="flip(-1)">
        <ChevronLeft />上一页
      </button>
      <small class="folio"
        ><span v-if="fixed"
          >第 {{ current.idx + 1
          }}{{ pdfCount === 2 ? "–" + (current.idx + 2) : "" }} /
          {{ current.count }} 页</span
        >
        <span v-else>第 {{ current.idx + 1 }} / {{ current.count }} 节</span>
        <span class="track" aria-hidden="true"
          ><i
            :style="{
              width:
                (fixed
                  ? (current.idx + pdfCount) / current.count
                  : (leaf + 1) / total) *
                  100 +
                '%',
            }"
          ></i
        ></span>
        <span v-if="!fixed" class="pageNo"
          >本节 {{ displayPages }} / {{ realPages }} 页</span
        ><span class="percent" title="全书进度">{{
          progress(current)
        }}</span></small
      >
      <button
        v-if="current.idx + pdfCount === current.count && leaf + 1 === total"
        @click="
          if (fixed) current.idx = current.count - 1;
          current.pos = 1;
          home();
        "
      >
        读完，返回书架
      </button>
      <button v-else @click="flip(1)">下一页<ChevronRight /></button>
    </footer>
    <div class="pick" v-if="selection && !draft" @mousedown.prevent>
      <button @click="persist(selection)"><Underline />划线</button>
      <button @click="editNote(selection)"><NotebookPen />写笔记</button>
      <button title="取消选中" @click="selection = undefined"><X /></button>
    </div>
    <div v-if="draft" class="shade">
      <form class="dialog noteForm" @submit.prevent="persist(draft)">
        <h3>{{ draft.id ? "编辑笔记" : "写笔记" }}</h3>
        <blockquote>{{ draft.quote }}</blockquote>
        <textarea
          placeholder="写下你的想法"
          v-model="draft.note"
          maxlength="5000"
          @keydown.ctrl.enter.prevent="persist(draft)"
        ></textarea>
        <footer>
          <button type="button" @click="draft = undefined">取消</button
          ><button class="primary">保存</button>
        </footer>
      </form>
    </div>
    <div class="panel" v-if="settings">
      <div class="panelTop">
        <strong>阅读设置</strong
        ><button title="关闭设置" @click="settings = false"><X /></button>
      </div>
      <div class="palette">
        <button
          v-for="(t, i) in ['白纸', '暖黄', '豆绿', '夜间']"
          :key="i"
          :aria-pressed="prefs.theme === i"
          @click="prefs.theme = i"
        >
          <span :class="'theme' + i"><Check v-if="prefs.theme === i" /></span
          >{{ t }}
        </button>
      </div>
      <div class="typefaces">
        <button
          v-for="(font, i) in fonts"
          :key="i"
          :aria-pressed="prefs.font === i"
          :style="{ fontFamily: font.family }"
          @click="prefs.font = i"
        >
          {{ font.name }}
        </button>
      </div>
      <label
        >字号<input
          type="range"
          min="15"
          max="36"
          v-model.number="prefs.size"
        /><output>{{ prefs.size }}</output></label
      >
      <label
        >行距<input
          type="range"
          min="1.4"
          max="2.8"
          step=".05"
          v-model.number="prefs.line"
        /><output>{{ prefs.line }}</output></label
      >
      <label
        >段距<input
          type="range"
          min="0"
          max="1.2"
          step=".02"
          v-model.number="prefs.gap"
        /><output>{{ prefs.gap }}</output></label
      >
      <label
        >页宽<input
          type="range"
          min="430"
          max="1050"
          step="10"
          v-model.number="prefs.width"
        /><output>{{ prefs.width }}</output></label
      >
      <label class="motion"
        >双页阅读<input type="checkbox" v-model="prefs.dual"
      /></label>
      <label class="motion"
        >翻页动画<input type="checkbox" v-model="prefs.animate"
      /></label>
      <small>← → 翻页　·　双击正文或 F11 切换沉浸阅读</small>
    </div>
  </main>
  <div class="shade" v-if="footnote" @click.self="footnote = ''">
    <div class="dialog footnote" role="dialog" aria-label="脚注">
      <h3>脚注</h3>
      <p>{{ footnote }}</p>
      <footer>
        <button class="primary" @click="footnote = ''">返回正文</button>
      </footer>
    </div>
  </div>
  <div
    v-if="viewer"
    class="viewer"
    @click.self="viewer = ''"
    @wheel.prevent="zoom($event.deltaY < 0 ? 0.25 : -0.25)"
  >
    <img
      :src="viewer"
      draggable="false"
      @pointerdown="dragStart"
      @pointermove="dragMove"
      @dblclick="zoom(scale === 1 ? 1 : -5)"
      :style="{
        transform:
          'translate(' +
          offset.x +
          'px,' +
          offset.y +
          'px) scale(' +
          scale +
          ')',
      }"
    />
    <div>
      <button @click="zoom(-0.25)">−</button
      >{{ Math.round(scale * 100) }}%<button @click="zoom(0.25)">＋</button
      ><button @click="viewer = ''">关闭</button>
    </div>
  </div>
  <button class="notice" v-if="error || delayedBusy" @click="error = ''">
    {{ error || importing || "正在处理…" }}
  </button>
</template>
