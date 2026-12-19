import { defineConfig } from "vite"
import { resolve } from "node:path"

export default defineConfig({
  build: {
    target: "es2022",
    assetsInlineLimit: 4096,
    rollupOptions: {
      input: {
        main: resolve(import.meta.dirname, "index.html"),
        features: resolve(import.meta.dirname, "features.html"),
        requests: resolve(import.meta.dirname, "requests.html"),
        admin: resolve(import.meta.dirname, "admin.html"),
      },
    },
  },
  server: {
    host: true,
    port: 4400,
    proxy: {
      "/api": "http://127.0.0.1:8787",
    },
  },
})
