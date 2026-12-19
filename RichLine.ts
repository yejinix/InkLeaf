import { h, type VNodeChild } from "vue";
const tags = ["strong", "em", "sup", "sub", "u", "s", "code"];
function inline(text: string) {
  const result: VNodeChild[] = [];
  const stack: { name: string; children: VNodeChild[]; note?: string }[] = [];
  let children = result;
  for (const part of text.split(
    /(\ue030[^\ue031]*\ue031|[\ue010-\ue01d\ue032])/,
  )) {
    if (!part) continue;
    if (part.startsWith("\ue030")) {
      stack.push({ name: "note", children, note: part.slice(1, -1) });
      children = [];
      continue;
    }
    if (part === "\ue032") {
      if (stack.at(-1)?.name === "note") {
        const nested = children,
          link = stack.pop()!;
        children = link.children;
        children.push(
          h(
            "button",
            {
              class: "footnoteLink",
              "data-note": link.note,
              title: "查看脚注",
            },
            nested.length ? nested : ["注"],
          ),
        );
      }
      continue;
    }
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
    return h("table", { class: "bookTable" }, [
      h(
        "tbody",
        line.split("\n").map((row) => {
          const head = row.charCodeAt(0) === 0xe008;
          return h(
            "tr",
            { class: ["tableRow", { tableHead: head }] },
            row
              .slice(1)
              .split("\ue009")
              .map((cell) => {
                const colspan = 1 + (cell.match(/\ue00a/g)?.length ?? 0),
                  rowspan = 1 + (cell.match(/\ue00b/g)?.length ?? 0);
                return h(
                  head ? "th" : "td",
                  { colspan, rowspan },
                  inline(cell.replace(/[\ue00a\ue00b]/g, "")),
                );
              }),
          );
        }),
      ),
    ]);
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
