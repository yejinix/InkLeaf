import { readdirSync,readFileSync } from "node:fs";
import { defineConfig } from "vite";
import vue from "@vitejs/plugin-vue";
export default defineConfig({
  build: { assetsInlineLimit:0,reportCompressedSize:false },
  plugins: [
    vue(),
    {
      name: "pdf-resources",
      generateBundle() {
        for (const name of ["cmaps", "standard_fonts", "iccs", "wasm"])
{
 const dir="node_modules/pdfjs-dist/"+name
 for(const entry of readdirSync(dir,{withFileTypes:true})){
 if(entry.isFile())this.emitFile({type:"asset",fileName:"pdf-assets/"+name+"/"+entry.name,source:readFileSync(dir+"/"+entry.name)})
 }
 }
 },
 },
 ],
 server:{host:"localhost",port:53162,strictPort:true}
})
