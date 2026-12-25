import { fileURLToPath } from "node:url"
import tailwindcss from "@tailwindcss/vite"
import react from "@vitejs/plugin-react"
import { defineConfig } from "vite"

const here = (path) => fileURLToPath(new URL(path, import.meta.url))

const sampleOwner = {
  name: "sample-owner",
  enforce: "pre",
  transform(code, id) {
    if (!id.endsWith("/model/page.ts")) return
    return code
      .replace('location.hostname.split(".")[0] ?? ""', '"maya"')
      .replace("location.host", '"maya.textsatchel.com"')
  },
  transformIndexHtml: () => [{ tag: "script", attrs: { src: "/shared/sample.js" }, injectTo: "head-prepend" }],
}

export default defineConfig({
  root: here("../page"),
  base: "/board/",
  plugins: [sampleOwner, react(), tailwindcss()],
  resolve: { alias: { "@": here("../page/src") } },
  build: { outDir: here("./dist/board"), emptyOutDir: true },
})
