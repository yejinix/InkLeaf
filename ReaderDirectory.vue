<script setup lang="ts">
import { ref, computed, nextTick, onMounted, onUnmounted, watch } from "vue";
import { Search, X, LocateFixed, Undo2 } from "lucide-vue-next";
const props = defineProps<{
  titles: string[];
  index: number;
  previous?: number;
}>();
const emit = defineEmits<{ jump: [index: number]; back: []; close: [] }>();
const input = ref<HTMLInputElement>(),
  scroll = ref<HTMLElement>(),
  term = ref(""),
  cursor = ref(-1);
const height = ref(0),
  top = ref(0),
  row = 44;
const normalize = (s: string) =>
  s.normalize("NFKC").replace(/\s/g, "").toLowerCase();
const entries = computed(() =>
  props.titles.map((title, index) => ({ title, index, key: normalize(title) })),
);
const query = computed(() => normalize(term.value));
const results = computed(() => {
  const q = query.value;
  if (!q) return entries.value;
  if (/^#?\d+$/.test(q)) {
    const item = entries.value[Number(q.replace("#", "")) - 1];
    return item ? [item] : [];
  }
  return entries.value.filter((v) => v.key.includes(q));
});
const start = computed(() => Math.max(0, Math.floor(top.value / row) - 5));
const visible = computed(() =>
  results.value.slice(
    start.value,
    start.value + Math.ceil(height.value / row) + 11,
  ),
);
function reveal(i: number, center = false) {
  const box = scroll.value;
  if (!box || i < 0) return;
  const y = i * row;
  if (
    center ||
    y < box.scrollTop ||
    y + row > box.scrollTop + box.clientHeight
  ) {
    box.scrollTop = Math.max(0, y - (box.clientHeight - row) / 2);
    top.value = box.scrollTop;
  }
}
function locate() {
  term.value = "";
  input.value?.blur();
  nextTick(() => {
    cursor.value = -1;
    reveal(props.index, true);
  });
}
function search() {
  input.value?.focus();
  input.value?.select();
}
defineExpose({ search });
function move(e: KeyboardEvent) {
  if (e.isComposing) return;
  if (e.key === "Escape") {
    e.stopPropagation();
    if (term.value) {
      locate();
      search();
    } else emit("close");
    return;
  }
  if (!results.value.length) return;
  if (e.key === "ArrowDown" || e.key === "ArrowUp") {
    e.preventDefault();
    const i =
      cursor.value < 0
        ? results.value.findIndex((v) => v.index === props.index)
        : cursor.value;
    cursor.value = Math.min(
      results.value.length - 1,
      Math.max(0, i + (e.key === "ArrowDown" ? 1 : -1)),
    );
    reveal(cursor.value);
  } else if (e.key === "Enter") {
    e.preventDefault();
    const target =
      results.value[cursor.value] ??
      (query.value ? results.value[0] : undefined);
    if (target) select(target.index);
  }
}
function select(n: number) {
  input.value?.blur();
  cursor.value = -1;
  emit("jump", n);
}
watch(
  query,
  () => {
    cursor.value = query.value && results.value.length ? 0 : -1;
    if (scroll.value) scroll.value.scrollTop = top.value = 0;
    if (!query.value) nextTick(() => reveal(props.index, true));
  },
  { flush: "post" },
);
watch(
  () => props.index,
  () => {
    if (!query.value) reveal(props.index);
  },
  { flush: "post" },
);
const observer = new ResizeObserver(() => {
  height.value = scroll.value?.clientHeight ?? 0;
});
onMounted(() => {
  height.value = scroll.value!.clientHeight;
  observer.observe(scroll.value!);
  reveal(props.index, true);
});
onUnmounted(() => observer.disconnect());
</script>
<template>
  <nav aria-label="章节目录">
    <div class="searchBox">
      <Search :size="16" /><input
        ref="input"
        aria-label="章节名或目录序号"
        placeholder="章节名或目录序号"
        v-model="term"
        @keydown="move"
      />
      <button v-if="term" title="清空搜索" @click="locate"><X /></button>
      <kbd v-else @click="search">Ctrl G</kbd>
    </div>
    <div class="summary">
      <span aria-live="polite">{{
        query ? "找到 " + results.length + " 节" : "共 " + titles.length + " 节"
      }}</span>
      <button @click="locate" title="定位当前章节">
        <LocateFixed />当前章
      </button>
    </div>
    <div class="rows" ref="scroll" @scroll="top = scroll!.scrollTop">
      <div v-if="!results.length" class="emptyToc">
        {{
          /^#?\d+$/.test(query)
            ? "请输入 1 到 " + titles.length + " 之间的目录序号"
            : "没有匹配的章节"
        }}
      </div>
      <div
        :style="{ height: results.length * row + 'px', position: 'relative' }"
      >
        <button
          v-for="(item, i) in visible"
          :key="item.index"
          class="chapter"
          :title="item.title"
          :aria-current="item.index === index ? 'location' : undefined"
          :class="{
            activeChapter: item.index === index,
            chosen: cursor === start + i,
          }"
          :style="{ top: (start + i) * row + 'px', height: row + 'px' }"
          @click="select(item.index)"
        >
          <small>{{ item.index + 1 }}</small><span>{{ item.title }}</span>
        </button>
      </div>
    </div>
    <button
      v-if="previous !== undefined"
      class="back"
      @click="
        emit('back');
        locate();
      "
      :title="titles[previous] + ' (Alt+←)'"
    >
      <Undo2 />回到第 {{ previous + 1 }} 节的原位置
    </button>
  </nav>
</template>
<style scoped>
nav {
  display: flex;
  flex-direction: column;
  flex: none;
  width: clamp(244px, 25vw, 310px);
  border-right: 1px solid var(--line);
  background: color-mix(in srgb, var(--ink) 2%, var(--page));
  padding: 16px 0 0;
}
.searchBox,
.summary {
  display: flex;
  align-items: center;
  gap: 7px;
  margin: 0 14px;
}
.searchBox {
  padding: 0 9px;
  height: 38px;
  border: 1px solid var(--line);
  border-radius: 8px;
  background: var(--page);
  color: var(--muted);
}
.searchBox:focus-within {
  border-color: var(--accent);
}
.searchBox input {
  flex: 1;
  color: var(--ink);
  font-size: 13px;
}
.reader .searchBox input:focus-visible {
  outline: none;
}
kbd {
  font: 11px "Segoe UI";
  cursor: pointer;
}
.summary {
  justify-content: space-between;
  font-size: 12px;
  color: var(--muted);
  padding: 9px 0;
}
.summary button,
.searchBox button {
  font-size: 12px;
  gap: 5px;
  padding: 5px;
  color: var(--accent);
}
button svg {
  width: 15px;
  height: 15px;
}
.rows {
  flex: 1;
  min-height: 0;
  overflow: auto;
  overflow-anchor: none;
  scrollbar-width: thin;
  padding: 0 9px;
}
.chapter {
  position: absolute;
  left: 0;
  width: 100%;
  justify-content: flex-start;
  padding: 0 10px;
  gap: 12px;
  text-align: left;
  font-size: 13px;
}
.chapter small {
  min-width: 3.3ch;
  text-align: right;
  font: 12px "Segoe UI";
  font-variant-numeric: tabular-nums;
}
.chapter span {
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}
.chosen {
  box-shadow: inset 0 0 0 1px var(--accent);
}
.emptyToc {
  padding: 28px 12px;
  text-align: center;
  font-size: 13px;
  color: var(--muted);
}
.back {
  flex: none;
  border-top: 1px solid var(--line);
  border-radius: 0;
  color: var(--accent);
  font-size: 13px;
  height: 46px;
}
</style>
