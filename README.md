# 墨页 InkLeaf

墨页是一款面向 Windows 的本地电子书阅读器。正文像纸书一样左右翻页，支持单页和双页。导入后可离线阅读，不需要账号。

## 功能

- 导入 TXT、EPUB、MOBI、AZW3、PDF、FB2、RTF。不支持受 DRM 保护的文件。
- 可调整字号、行距、段距和页宽。EPUB 支持部分插图和富文本，包括标题、引用、列表和表格；不保证完全还原出版物样式。
- PDF 保留原始版面。文本格式可用目录、全文搜索、书签、划线和笔记；扫描 PDF 不做 OCR。
- 书架可分类，阅读进度和标注保存在当前 Windows 用户的本地数据目录，不做云同步。

## 从源码运行

项目使用 Tauri 2、Rust、Vue 3、TypeScript 和 SQLite。需要 Windows x64、Node.js 22.12 或更新的 22.x 版本，以及 [Tauri 的 Windows 构建依赖](https://v2.tauri.app/start/prerequisites/#windows)，包括 Rust、C++ Build Tools 和 WebView2。

在仓库目录运行：

```powershell
npm ci
npm run tauri -- dev
```

前端开发服务使用端口 53162。构建前端和不打包的 Windows 程序：

```powershell
npm run build
npm run tauri -- build --no-bundle
```

仓库仅提供源码，不包含预编译程序、书库和测试电子书。不同 Windows 构建环境的输出位置可能不同；以 Tauri 打印的路径为准。应用数据目录为 `%APPDATA%\io.github.yejinix.inkleaf`。

## 使用提示

- 如果旧版已导入的 EPUB 想使用新排版，需要重新导入原文件。同文件直接再导会提示已在书架中。移出书架不删除原文件，但会删除该条目的阅读进度、书签、划线和笔记；有重要标注时先不要移除。
- 中文 TXT 会尝试识别编码，短文本或非标准文件可能误判。部分复杂或不规范的电子书可能无法导入。
- 测试页面 `tests/kindle-import.html` 使用合成数据；运行 `npm run dev` 后可通过本地开发服务打开。

## 许可证

墨页源码使用 [MIT 许可证](LICENSE)。第三方依赖仍遵循各自许可证，见 [THIRD_PARTY.md](THIRD_PARTY.md)。
