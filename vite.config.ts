import { fileURLToPath } from "node:url"
import react from "@vitejs/plugin-react"
import tailwindcss from "@tailwindcss/vite"
import { defineConfig } from "vitest/config"

const platform = process.env.TAURI_ENV_PLATFORM ?? process.platform
const font = platform === "macos" || platform === "darwin" ? "apple-font" : "inter"

export default defineConfig({
  plugins: [react(), tailwindcss()],
  resolve: {
    alias: {
      "@": fileURLToPath(new URL("./src", import.meta.url)),
      "@toolbox-font.css": fileURLToPath(new URL(`./src/${font}.css`, import.meta.url)),
    },
  },
  server: { port: 3000, strictPort: true, watch: { ignored: ["**/src-tauri/**"] } },
  test: { environment: "jsdom", include: ["src/**/*.test.{ts,tsx}"] },
})
