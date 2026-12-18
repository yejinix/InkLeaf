# Third-party components

The MIT license in this repository applies to InkLeaf's own source. External packages are not vendored and are governed by their own terms. See the pinned versions in `package-lock.json` and `src-tauri/Cargo.lock`, and each package's license and notices.

Main frontend dependencies: Vue, Pinia, fflate and @lingo-reader/mobi-parser (MIT); lucide-vue-next (ISC); pdfjs-dist (Apache-2.0, with separate notices for packaged assets); @tauri-apps/api (MIT OR Apache-2.0). PDF.js's CMaps, fonts, ICC profiles and WebAssembly assets are obtained from pdfjs-dist at build time; binary distributors should review and preserve the relevant upstream notices and license files.
