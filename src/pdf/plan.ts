import type { Info } from "../model"
export type Source = Info & { selected: boolean }
export type Details = {
  pages: number
  signed: boolean
  encrypted: boolean
  scanned: boolean
  width: number
  height: number
  metadata: Record<string, string>
}
export type Page = { file: number; page: number; turn: number }
export const blank = (): Page => ({ file: 0, page: 0, turn: 0 })
export const defaults = (mode: string) => ({
  mode,
  pages: [] as Page[],
  extra: [] as string[],
  logo: null as string | null,
  ranges: "",
  individual: mode === "split",
  format: "png",
  quality: mode === "compress" ? 95 : 85,
  dpi: 144,
  paper: "a4",
  landscape: false,
  margin: 24,
  lossy: false,
  downsample: 0,
  strip: false,
  text: "",
  header: "",
  footer: "",
  numbers: false,
  crop: [0, 0, 0, 0],
  title: "",
  author: "",
  subject: "",
  keywords: "",
  acknowledge: false,
  allowPlain: false,
})
export type Settings = ReturnType<typeof defaults>
export type Edit = Settings & { password?: string; newPassword?: string }
export function generate(details: Details[]) {
  return details.flatMap(({ pages }, file) =>
    Array.from({ length: pages }, (_, i) => ({ file, page: i + 1, turn: 0 })),
  )
}
export function selectedRange(set: Set<number>) {
  return [...set]
    .sort((a, b) => a - b)
    .map((i) => i + 1)
    .join(",")
}
export function move(pages: Page[], from: number, to: number) {
  const next = pages.slice()
  next.splice(to, 0, ...next.splice(from, 1))
  return next
}
export function revise(pages: Page[], selected: Set<number>, action: string) {
  if (action === "Reverse") return [...pages].reverse()
  return pages.flatMap((p, i) => {
    if (!selected.has(i)) return [p]
    switch (action) {
      case "Rotate":
        return [{ ...p, turn: (p.turn + 90) % 360 }]
      case "Duplicate":
        return [p, { ...p }]
      case "Delete":
        return []
      default:
        return [p]
    }
  })
}
export const presets: Record<string, Partial<Settings>> = {
  "Maximum Quality": { lossy: false, downsample: 0, quality: 95 },
  Balanced: { lossy: true, downsample: 2048, quality: 84 },
  "Maximum Compression": { lossy: true, downsample: 1280, quality: 62 },
}
export type History = {
  past: Settings[]
  current: Settings
  future: Settings[]
}
export const initial = (current: Settings): History => ({
  past: [],
  current,
  future: [],
})
export function change(
  h: History,
  action: { load: Settings } | Partial<Settings> | "undo" | "redo" | "reset",
): History {
  if (typeof action === "object" && "load" in action)
    return initial(action.load)
  const { past, current, future } = h
  if (action === "undo")
    return past.length
      ? {
          current: past.at(-1)!,
          past: past.slice(0, -1),
          future: [current, ...future],
        }
      : h
  if (action === "redo")
    return future.length
      ? {
          current: future[0],
          past: [...past, current],
          future: future.slice(1),
        }
      : h
  return {
    current:
      action === "reset" ? defaults(current.mode) : { ...current, ...action },
    past: [...past.slice(-19), current],
    future: [],
  }
}
