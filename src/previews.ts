import { invoke } from "@tauri-apps/api/core"
import type { Info } from "./model"

const pending = new Map<Info, (url: string) => void>()
const cache = new Map<Info, string>()
const budget = 8 * 1024 * 1024
let bytes = 0
let running = false
let generation = 0

function cacheImage(info: Info, url: string) {
  if (cache.has(info)) return
  cache.set(info, url)
  bytes += url.length * 2
  for (const [key, image] of cache) {
    if (bytes <= budget && cache.size <= 128) break
    cache.delete(key)
    bytes -= image.length * 2
  }
}

async function soundThumbnail(file: Info) {
  const canvas = document.createElement("canvas")
  canvas.width = 96
  canvas.height = 64
  const c = canvas.getContext("2d")
  if (!c) return ""
  const peaks = await invoke<number[]>("media_view", {
    path: file.path,
    request: { kind: "wave", at: 0, length: 3, track: 0 },
  })
  const max = Math.max(1, ...peaks)
  c.fillStyle = "#2a2050"
  c.fillRect(0, 0, 96, 64)
  c.fillStyle = "#b59aff"
  for (let i = 0; i < 32; i++) {
    const bar = Math.max(
      1,
      (24 *
        Math.max(
          0,
          ...peaks.slice(
            Math.floor((i * peaks.length) / 32),
            Math.ceil(((i + 1) * peaks.length) / 32),
          ),
        )) /
        max,
    )
    c.fillRect(i * 3, 32 - bar, 2, 2 * bar)
  }
  return canvas.toDataURL()
}

async function serve() {
  if (running) return
  running = true
  try {
    while (pending.size) {
      const [file, show] = pending.entries().next().value!
      pending.delete(file)
      try {
        const started = generation
        const url = file.image
          ? await invoke<string>("preview", { path: file.path })
          : /\.(wav|flac|mp3|opus|ogg|aac|m4a|aiff?)$/i.test(file.name)
            ? await soundThumbnail(file)
            : await invoke<string>("media_view", {
                path: file.path,
                request: { kind: "still", at: 0, size: 112 },
              })
        if (started === generation) cacheImage(file, url)
        show(url)
      } catch {
        show("")
      }
    }
  } finally {
    running = false
  }
}
export function preview(file: Info, show: (url: string) => void) {
  const hit = cache.get(file)
  if (hit) {
    cache.delete(file)
    cache.set(file, hit)
    show(hit)
    return
  }
  let mounted = true
  const render = (url: string) => {
    if (mounted) show(url)
  }
  pending.set(file, render)
  void serve()
  return () => {
    mounted = false
    if (pending.get(file) === render) pending.delete(file)
  }
}
export function clearPreviews() {
  generation++
  pending.clear()
  cache.clear()
  bytes = 0
}
