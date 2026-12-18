# 墨页 InkLeaf

**把电脑里的小说，读成手里的书。**

墨页是一款 Windows 本地阅读器。正文不必往下滚，点左右页边就能翻页；换到双页，大屏上像摊开一本书。合上窗口，下次从上次读到的地方接着读。不用注册，也不用把书传到云端。

**[下载 Windows x64 版（ZIP）](https://github.com/yejinix/InkLeaf/releases/download/v0.1.0/InkLeaf-0.1.0-windows-x64.zip)** · [版本记录与校验值](https://github.com/yejinix/InkLeaf/releases)

解压整个 ZIP，双击 `InkLeaf.exe`。不用安装 Rust；请让 `WebView2Loader.dll` 留在 EXE 旁边。如果系统没有 WebView2，先从 [Microsoft 下载 Evergreen WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/#download-section)。

![墨页双页阅读实拍：左页是章节开头，右页接着正文](docs/reading.png)

*双页阅读实拍，正文为自写的示例，不随软件下载。*

## 在墨页里读书

- **翻页按自己的习惯。** 单页、双页随手切换，字号、行距和页宽可调。按 `F11` 只留正文。
- **下次回来不必找。** 手边的书可以按类放好；读到哪里、划过哪句话、写过什么笔记，都留在这台电脑上。
- **长篇也能找得快。** `Ctrl + G` 跳目录，`Ctrl + F` 找正文，`Ctrl + D` 给当前页加书签。也可以点页边，或用方向键、空格翻页。

**支持 TXT、EPUB、MOBI、AZW3、PDF、FB2 和 RTF。** 请使用不受 DRM 保护的文件。EPUB 能显示插图、引用、列表和表格，但不是原出版版式的逐页复刻；PDF 保留原页，扫描件不做文字识别。

如果是用旧版墨页导入的 EPUB，想用上新版排版，可以移出书架后再导入原文件。移出不删原文件，但这本书在墨页里的进度、书签、划线和笔记会一并清除。

## 从源码运行

准备 Node.js 24、Rust 和 [Tauri 的 Windows 构建依赖](https://v2.tauri.app/start/prerequisites/#windows)，然后在仓库目录运行：

```powershell
npm ci
npm run tauri -- dev
```

需要编译 Windows 程序时，用 `npm run tauri -- build --no-bundle`。墨页用 Tauri、Vue 和 SQLite；Windows 数据在 `%APPDATA%\io.github.yejinix.inkleaf`，不在程序目录。

源码采用 [MIT 许可证](LICENSE)。打包版包含依赖的原始许可与声明，详见 [第三方许可](THIRD_PARTY.md)。
