import { defineConfig } from "vite"

export default defineConfig({
  build: { target: "es2022", assetsInlineLimit: 4096 },
  server: { port: 4400 },
})
