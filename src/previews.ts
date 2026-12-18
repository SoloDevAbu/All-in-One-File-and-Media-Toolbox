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
