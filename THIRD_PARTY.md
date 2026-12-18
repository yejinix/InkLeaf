# 第三方许可 / Third-party notices

墨页自身源码采用 [MIT](LICENSE)。依赖项不受墨页的 MIT 许可证替代，各自继续使用原许可。依赖的版本见 `package-lock.json` 和 `src-tauri/Cargo.lock`。

Windows 发布包的 `THIRD-PARTY-LICENSES/` 里有可直接打开的完整许可、声明和组件清单：

- **WebView2Loader.dll** 来自微软 SDK 1.0.3800.47（BSD 3-Clause），附 SDK 的原始 `LICENSE.txt` 和 `NOTICE.txt`。包内不含 WebView2 Runtime。
- **PDF.js** 来自 `pdfjs-dist` 6.5.438（Apache 2.0），另附 CMaps、字体、ICC 和 WebAssembly 资源的原始许可。
- **其他依赖**包括 Windows Rust 运行依赖、前端依赖和工具链的运行时声明。对于 MPL 2.0 组件，包内列出对应版本的原始源码下载地址。

The MIT license covers InkLeaf's own source. The Windows release carries original notices and source links for third-party components in `THIRD-PARTY-LICENSES/`; those components retain their own licenses.
