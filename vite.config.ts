import { mkdirSync, readdirSync, readFileSync, writeFileSync } from "node:fs"
import { join } from "node:path"
import { deflateSync, inflateSync } from "node:zlib"
import { fileURLToPath } from "node:url"
import react from "@vitejs/plugin-react"
import tailwindcss from "@tailwindcss/vite"
import { defineConfig } from "vitest/config"

const platform = process.env.TAURI_ENV_PLATFORM ?? process.platform
const apple = platform === "macos" || platform === "darwin"
const windows = platform === "windows" || platform === "win32"
const font = apple || windows ? "system-font" : "inter"

// Apple disk images compress raw text better. Keep the normal Tauri provider
// on macOS so startup never needs to inflate the dashboard bundle.
function desktopAssets(source: string, target: string) {
  const entries = readdirSync(source, { withFileTypes: true })
  mkdirSync(target, { recursive: true })
  for (const entry of entries) {
    const src = join(source, entry.name),
      dest = join(target, entry.name)
    if (src === target) throw new Error("Reserved native asset folder")
    if (entry.isDirectory()) {
      desktopAssets(src, dest)
      continue
    }
    if (!entry.isFile()) throw new Error("Unexpected build entry " + src)
    const raw = readFileSync(src)
    if (!apple && /\.(js|css)$/.test(entry.name)) {
      if (raw.length > 8 * 1024 * 1024)
        throw new Error("Split large frontend asset " + src)
      const body = deflateSync(raw, { level: 9 })
      if (!inflateSync(body).equals(raw))
        throw new Error("Invalid desktop asset " + src)
      const size = Buffer.alloc(4)
      size.writeUInt32LE(raw.length)
      writeFileSync(dest, Buffer.concat([size, body]))
    } else writeFileSync(dest, raw)
  }
}

export default defineConfig({
  build: { emptyOutDir: true, rolldownOptions: { input: ["index.html", "panel.html"] } },
  plugins: [
    react(),
    tailwindcss(),
    {
      name: "desktop-assets",
      apply: "build",
      writeBundle() {
        desktopAssets("dist", "dist/native")
      },
    },
  ],
  resolve: {
    alias: {
      "@": fileURLToPath(new URL("./src", import.meta.url)),
      "@toolbox-font.css": fileURLToPath(
        new URL(`./src/${font}.css`, import.meta.url),
      ),
    },
  },
  server: {
    port: 3000,
    strictPort: true,
    watch: { ignored: ["**/src-tauri/**"] },
  },
  test: { environment: "jsdom", include: ["src/**/*.test.{ts,tsx}"] },
})
