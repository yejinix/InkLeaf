# 墨页 InkLeaf

**把电脑里的小说，读成手里的书。**

墨页是一款 Windows 本地阅读器。正文不必往下滚，点左右页边就能翻页；换到双页，大屏上像摊开一本书。合上窗口，下次从上次读到的地方接着读。不用注册，也不用把书传到云端。

**[下载 Windows x64 版（ZIP）](https://github.com/yejinix/InkLeaf/releases/download/v0.1.1/InkLeaf-0.1.1-windows-x64.zip)** · [版本记录与校验值](https://github.com/yejinix/InkLeaf/releases)

解压整个 ZIP，双击 `InkLeaf.exe`。不用安装 Rust；请让 `WebView2Loader.dll` 留在 EXE 旁边。如果系统没有 WebView2，先从 [Microsoft 下载 Evergreen WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/#download-section)。

![墨页双页阅读实拍：左页是章节开头，右页接着正文](docs/reading.png)

*双页阅读实拍，正文为自写的示例，不随软件下载。*

## 在墨页里读书

- **翻页按自己的习惯。** 单页、双页随手切换，字号、行距和页宽可调。按 `F11` 只留正文。
- **下次回来不必找。** 手边的书可以按类放好；读到哪里、划过哪句话、写过什么笔记，都留在这台电脑上。
- **长篇也能找得快。** `Ctrl + G` 跳目录，`Ctrl + F` 找正文，`Ctrl + D` 给当前页加书签。也可以点页边，或用方向键、空格翻页。

**支持 TXT、EPUB、MOBI、AZW3、PDF、FB2 和 RTF。** 请使用不受 DRM 保护的文件。EPUB 能显示插图、引用、列表和表格，但不是原出版版式的逐页复刻；PDF 保留原页，扫描件不做文字识别。

## v0.1.1 新功能与升级说明

从 v0.1.0 升级时，将新版完整解压到新目录，启动后会自动沿用现有书架。

- 打开「书架管理」，选择「备份书架到文件」，保存到新的 `.db` 文件。文件包含本地正文、PDF、封面、插图、分类、进度和标注，请妥善保管。字体、主题等窗口偏好另行保存。
- 「从旧版墨页迁移」只读打开 `%APPDATA%\com.inkleaf.reader\library.db`。「从备份合并恢复」可选择自己的备份。两种方式都按书籍的内部文件标识补入缺少的书，遇到重复项保留当前进度和标注。恢复不会回滚已有书籍，也不会合并同一本书的两套笔记。
- 新导入的 EPUB 支持部分外链和内嵌样式、常用行内格式、带合并单元格的表格、静态 SVG 基本图形和可点击的脚注。目录按阅读顺序显示，使用 EPUB 3 导航或 NCX 的层级缩进，每个正文文件保留一个目录项。跨文件脚注依赖书中的注释标记。书籍脚本、远程资源和自带字体不会加载。
- 已入库的 EPUB 和迁移的旧书保留原有排版。想比较新版效果时，可以给原 EPUB 的副本换个文件名再导入。移出旧书会同时清除其进度、书签和笔记。
- PDF 支持单页、双页及 100% 到 300% 缩放。用 Ctrl 加滚轮调节，点击百分比恢复适合窗口。放大后用滚轮平移，方向键翻页。双页选字标注请在同一页内完成。
- PDF 最大 512 MB，使用临时磁盘空间分块导入，写入完成后即可阅读。文字索引在后台生成，退出后下次启动会续建。索引完成前搜索只包含已处理的页。8 MB 及以上的 TXT 和 EPUB 分块传到 Rust，解析时仍需完整的原始文件缓冲区。

## 从源码运行

准备 Node.js 24、Rust 和 [Tauri 的 Windows 构建依赖](https://v2.tauri.app/start/prerequisites/#windows)，然后在仓库目录运行：

```powershell
npm ci
npm run tauri -- dev
```

需要编译 Windows 程序时，用 `npm run tauri -- build --no-bundle`。墨页用 Tauri、Vue 和 SQLite；Windows 数据在 `%APPDATA%\io.github.yejinix.inkleaf`，不在程序目录。

开发时可在前端构建后运行 `cargo test --manifest-path src-tauri/Cargo.toml --features tauri/custom-protocol`。装有 Playwright 和 Edge 时，运行 `node tests/reader.cjs` 可用模拟的本地接口检查搜索、排版、分块传输、PDF 和 Kindle 导入。

源码采用 [MIT 许可证](LICENSE)。打包版包含依赖的原始许可与声明，详见 [第三方许可](THIRD_PARTY.md)。
