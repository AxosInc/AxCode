import { defineConfig } from "vite"
import { resolve } from "node:path"

export default defineConfig({
  build: {
    target: "es2022",
    assetsInlineLimit: 4096,
    rollupOptions: {
      input: { main: resolve(import.meta.dirname, "index.html"), features: resolve(import.meta.dirname, "features.html") },
    },
  },
  server: { port: 4400 },
})
