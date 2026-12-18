import { h, type VNodeChild } from "vue";
const tags = ["strong", "em", "sup", "sub", "u", "s", "code"];
function inline(text: string) {
  const result: VNodeChild[] = [];
  const stack: { name: string; children: VNodeChild[] }[] = [];
  let children = result;
  for (const part of text.split(/([\ue010-\ue01d])/)) {
    if (!part) continue;
    const id = part.charCodeAt(0) - 0xe010;
    if (id < 0 || id > 13) {
      children.push(part);
      continue;
    }
    const name = tags[id >> 1];
    if (!(id % 2)) {
      const inner: VNodeChild[] = [];
      stack.push({ name, children });
      children = inner;
    } else if (stack.at(-1)?.name === name) {
      const nested = children;
      children = stack.pop()!.children;
      children.push(h(name, nested));
    }
  }
  while (stack.length) {
    const item = stack.pop()!;
    item.children.push(h(item.name, children));
    children = item.children;
  }
  return result;
}
export default function RichLine({ line }: { line: string }) {
  if (line.startsWith("\ue000img:")) return h("p", "插图不可用");
  const kind = line.charCodeAt(0) - 0xe000;
  const raw = kind >= 1 && kind <= 8 ? line.slice(1) : line;
  if (kind === 7 || kind === 8)
    return h(
      "div",
      { class: ["tableRow", { tableHead: kind === 8 }] },
      raw.split("\ue009").map((t) => h("div", inline(t))),
    );
  return h(
    "p",
    {
      class: [
        "para",
        ["", "quoted", "listed", "centered", "aligned", "subhead", "verse"][
          kind
        ],
      ],
    },
    inline(raw),
  );
}
