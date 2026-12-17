export const formats = [
  "png",
  "jpg",
  "webp",
  "avif",
  "bmp",
  "tiff",
  "ico",
] as const
export type Format = (typeof formats)[number]
export type ImageTool = "compress" | "convert" | "resize" | "crop"
export type Box = { x: number; y: number; width: number; height: number }
export type Dimensions = [number, number]
export type Resize = {
  mode: "fit" | "fill" | "exact" | "percent"
  width: number
  height: number
  percent: number
  noUpscale: boolean
}
export type Recipe = {
  format: Format
  quality: number
  lossless: boolean
  targetKb: number | null
  optimize: boolean
  background: number[] | null
  keepExif: boolean
  keepProfile: boolean
  resize: Resize | null
  crop: Box | null
  angle: number
  flipX: boolean
  flipY: boolean
  pattern: string
  keepFolders: boolean
}
export type Preview = {
  before: string
  after: string
  original: Dimensions
  result: Dimensions
}
export const resizeDefaults: Resize = {
  mode: "fit",
  width: 1920,
  height: 1080,
  percent: 50,
  noUpscale: true,
}
export const presets = [
  ["Social post", 1080, 1080],
  ["Story", 1080, 1920],
  ["Profile picture", 400, 400],
  ["Thumbnail", 320, 180],
  ["Wallpaper", 2560, 1440],
  ["HD", 1280, 720],
  ["Full HD", 1920, 1080],
  ["4K", 3840, 2160],
  ["App icon", 256, 256],
] as const
export const compression = {
  "Maximum Quality": 98,
  Balanced: 82,
  "Maximum Compression": 35,
  "Web Optimized": 72,
}
export function initial(tool: ImageTool): Recipe {
  return {
    format: tool === "compress" ? "webp" : "png",
    quality: tool === "compress" ? 82 : 90,
    lossless: false,
    targetKb: null,
    optimize: tool === "compress",
    background: null,
    keepExif: false,
    keepProfile: false,
    resize: tool === "resize" ? resizeDefaults : null,
    crop: null,
    angle: 0,
    flipX: false,
    flipY: false,
    pattern: "{name}{suffix}",
    keepFolders: true,
  }
}
export function updateCodec(
  edit: Recipe,
  format: Format,
  lossless = false,
): Partial<Recipe> {
  const tags =
    ["jpg", "png", "avif"].includes(format) || (format === "webp" && lossless)
  return {
    format,
    lossless,
    keepExif: edit.keepExif && tags,
    keepProfile: edit.keepProfile && (tags || format === "tiff"),
    background:
      format === "jpg"
        ? (edit.background ?? [255, 255, 255])
        : edit.format === "jpg"
          ? null
          : edit.background,
    resize:
      format === "ico"
        ? { ...resizeDefaults, width: 256, height: 256 }
        : edit.resize,
  }
}
export const clamp = (v: number, min: number, max: number) =>
  Math.max(min, Math.min(max, v))
export function cropCenter([w, h]: Dimensions, ratio: number): Box {
  const width = Math.max(
    1,
    Math.round(Math.min(w * 0.8, h * 0.8 * (ratio || w / h))),
  )
  const height = Math.max(1, Math.min(h, Math.round(width / (ratio || w / h))))
  return {
    x: Math.floor((w - width) / 2),
    y: Math.floor((h - height) / 2),
    width,
    height,
  }
}
export function dragCrop(
  c: Box,
  handle: string,
  dx: number,
  dy: number,
  [w, h]: Dimensions,
  ratio: number,
): Box {
  if (handle === "move")
    return {
      ...c,
      x: clamp(c.x + dx, 0, w - c.width),
      y: clamp(c.y + dy, 0, h - c.height),
    }
  const left = handle.includes("w"),
    top = handle.includes("n")
  const anchorX = left ? c.x + c.width : c.x,
    anchorY = top ? c.y + c.height : c.y
  const maxW = left ? anchorX : w - anchorX,
    maxH = top ? anchorY : h - anchorY
  let width = clamp(
    c.width + (left ? -dx : handle.includes("e") ? dx : 0),
    1,
    maxW,
  )
  let height = clamp(
    c.height + (top ? -dy : handle.includes("s") ? dy : 0),
    1,
    maxH,
  )
  if (ratio) {
    width = clamp(
      Math.round(
        Math.min(
          maxH * ratio,
          handle === "s" || handle === "n" ? height * ratio : width,
        ),
      ),
      1,
      maxW,
    )
    height = clamp(Math.round(width / ratio), 1, maxH)
  }
  return {
    x: left ? anchorX - width : anchorX,
    y: top ? anchorY - height : anchorY,
    width,
    height,
  }
}
export type Timeline = { past: Recipe[]; present: Recipe; future: Recipe[] }
export function change(
  state: Timeline,
  patch: Partial<Recipe> | "undo" | "redo",
): Timeline {
  const { past, present, future } = state
  if (patch === "undo")
    return past.length
      ? {
          past: past.slice(0, -1),
          present: past[past.length - 1],
          future: [present, ...future],
        }
      : state
  if (patch === "redo")
    return future.length
      ? {
          past: [...past, present],
          present: future[0],
          future: future.slice(1),
        }
      : state
  return {
    past: [...past.slice(-49), present],
    present: { ...present, ...patch },
    future: [],
  }
}
export function savings(from: number, to: number) {
  const difference = from - to
  return { difference, percent: from ? (Math.abs(difference) * 100) / from : 0 }
}
