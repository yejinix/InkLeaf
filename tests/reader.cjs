// Browser integration with a simulated Tauri bridge. Requires Playwright and Edge.
const { chromium } = require("playwright");
(async () => {
  const { createServer } = await import("vite");
  const s = await createServer({
    server: { host: "127.0.0.1", port: 53162, strictPort: false },
    cacheDir: require("path").join(
      require("os").tmpdir(),
      "ink-review-" + process.pid,
    ),
  });
  let b;
  try {
    await s.listen();
    b = await chromium.launch({
      channel: process.env.INKLEAF_BROWSER || "msedge",
      headless: true,
    });
    const p = await b.newPage();
    p.setDefaultTimeout(18000);
    p.on("pageerror", (e) => console.error(e.message));
    p.on("console", (m) => {
      if (m.type() === "error") console.error(m.text().slice(0, 140));
    });
    p.on("response", (r) => {
      if (r.status() >= 400) console.warn(r.status(), r.url());
    });
    await p.setContent(
      "<style>section{break-after:page}</style><section>First</section><section>Second</section><section>Third</section>",
    );
    await p.evaluate(() => {
      const c = document.createElement("canvas");
      c.width = c.height = 800;
      const ctx = c.getContext("2d");
      let data = ctx.createImageData(800, 800);
      for (let i = 0; i < data.data.length; i += 4) {
        for (let j = 0; j < 3; j++) data.data[i + j] = Math.random() * 256;
        data.data[i + 3] = 255;
      }
      ctx.putImageData(data, 0, 0);
      c.style.width = "200px";
      document.querySelector("section").append(c);
    });
    const pdf = await p.pdf();
    console.log("PDF bytes", pdf.length);
    await p.addInitScript(() => {
      let books = [
          {
            id: 1,
            title: "Test EPUB",
            encoding: "EPUB",
            count: 1,
            idx: 0,
            pos: 0,
            updated: 0,
            has_cover: false,
          },
        ],
        parts = [],
        bytes;
      window.trace = [];
      window.chunkSizes = [];
      window.__TAURI_INTERNALS__ = {
        invoke: async (c, a) => {
          window.trace.push(c);
          switch (c) {
            case "book_chunk":
              window.chunkSizes.push(a.byteLength);
              break;
            case "finish_book":
              if (a.size) throw Error("Mock transfer complete");
              return;
            case "put_mark":
              window.lastMark = a;
              return;
            case "books":
              return books;
            case "part":
              return "Title\n天\ue010地\ue011玄黄\n\ue007\ue00aA\ue009B\n注释\ue030示例注释\ue031[1]\ue032";
            case "toc":
              return ["Title", "Two", "Three"];
            case "search_text":
              return [{ n: 0, count: 1, preview: "天地玄黄" }];
            case "pdf_begin":
              if (a.size) parts = [];
              break;
            case "pdf_chunk":
              parts.push(a);
              break;
            case "pdf_finish":
              bytes = await new Blob(parts).arrayBuffer();
              books.push({
                id: 2,
                title: "Test PDF",
                encoding: "PDF",
                count: a.pages,
                idx: 0,
                pos: 0,
                updated: 0,
                has_cover: false,
              });
              return 2;
            case "pdf_pending":
              return bytes ? [[2, 0]] : [];
            case "pdf_size":
              return bytes.byteLength;
            case "pdf_range":
              return bytes.slice(a.start, a.end);
            case "pdf_index":
              window.indexed = a.text;
              break;
            default:
              return [];
          }
        },
      };
    });
    const url = s.resolvedUrls.local[0];
    await p.goto(url);
    await p.getByTitle("Test EPUB", { exact: true }).first().click();
    await p.waitForSelector("article strong");
    await p.waitForSelector("td[colspan='2']");
    await p.locator(".footnoteLink").click();
    await p.waitForSelector(".footnote");
    await p.keyboard.press("Escape");
    console.log("table & note pass");
    await p.keyboard.press("Control+f");
    await p.locator(".drawer input").fill("天地玄");
    await p.locator(".drawer input").press("Enter");
    await p.waitForFunction(() => CSS.highlights.get("found")?.size === 1);
    if (
      (await p.evaluate(() =>
        Array.from(CSS.highlights.get("found"))[0].toString(),
      )) !== "天地玄"
    )
      throw Error("search mismatch");
    console.log("cross-style search pass");
    await p.locator(".reader header button").first().click();
    await p.locator('input[accept*=".txt"]').setInputFiles({
      name: "large.txt",
      mimeType: "text/plain",
      buffer: Buffer.alloc(8 * 1024 * 1024 + 29, 65),
    });
    await p.waitForFunction(
      () => window.chunkSizes.length === 9 && window.chunkSizes[8] === 29,
    );
    console.log("Large TXT chunking pass");
    await p.waitForFunction(() =>
      document
        .querySelector(".notice")
        ?.textContent.includes("Mock transfer complete"),
    );
    await p.locator('input[accept*=".pdf"]').setInputFiles({
      name: "sample.pdf",
      mimeType: "application/pdf",
      buffer: pdf,
    });
    try {
      await p.waitForSelector(".pdfSheet canvas");
      await p.waitForFunction(() => window.indexed?.length === 3);
      if (
        !(await p.evaluate(
          () => window.indexed.join("").trim() === "FirstSecondThird",
        ))
      )
        throw Error("PDF text mismatch");
      console.log("PDF index pass");
      await p.getByTitle("双页阅读").click();
      await p.waitForFunction(
        () => document.querySelectorAll(".pdfSheet").length === 2,
      );
      await p.evaluate(() => {
        let n = document.querySelectorAll(".pdfText")[1].querySelector("span");
        let r = document.createRange();
        r.selectNodeContents(n);
        getSelection().removeAllRanges();
        getSelection().addRange(r);
        n.dispatchEvent(new MouseEvent("mouseup", { bubbles: true }));
      });
      await p.locator(".pick button").first().click();
      await p.waitForFunction(
        () => window.lastMark?.n === 1 && window.lastMark.start === 0,
      );
      console.log("right page annotation pass");
      await p.getByTitle("放大", { exact: true }).click();
      await p.waitForSelector(".magnified");
      await p.keyboard.press("ArrowRight");
      await p.waitForSelector('.pdfSheet[data-page="2"]');
      console.log("PDF dual, zoom and next pass");
    } catch (error) {
      console.log(
        await p.evaluate(() => [
          document.querySelector(".notice")?.textContent,
          window.trace.slice(-25),
        ]),
      );
      throw error;
    }
    await p.goto(url + "tests/kindle-import.html");
    await p.waitForSelector("body[data-status]");
    console.log(await p.locator("#result").textContent());
    if ((await p.locator("body").getAttribute("data-status")) !== "passed")
      throw Error("Kindle test failed");
  } finally {
    await b?.close();
    await s.close();
  }
})();
