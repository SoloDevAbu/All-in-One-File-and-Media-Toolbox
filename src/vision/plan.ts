export type Point = [number, number]
export type Region = [number, number, number, number]
export type Stroke = { restore: boolean; radius: number; points: Point[] }
export type Edit = {
  model: string
  format: string
  flags: number
  pages: string
  region?: Region
  text?: string
  background: "transparent" | "blur" | "solid" | "image"
  backdrop?: string
  color: [number, number, number]
  smooth: number
  feather: number
  shift: number
  blur: number
  strokes: Stroke[]
}
export const defaults = (ocr: boolean): Edit => ({
  model: ocr ? "fast" : "compact",
  format: ocr ? "txt" : "png",
  flags: 12,
  pages: "",
  background: "transparent",
  color: [221, 222, 255],
  smooth: 12,
  feather: 0,
  shift: 0,
  blur: 10,
  strokes: [],
})
export function box([x, y]: Point, [a, b]: Point): Region {
  return [Math.min(x, a), Math.min(y, b), Math.abs(x - a), Math.abs(y - b)]
}
export type History = { done: Stroke[]; next: Stroke[] }
export function paint(
  h: History,
  event: Stroke | "undo" | "redo" | "reset",
): History {
  const { done, next } = h
  if (event === "reset") return { done: [], next: [] }
  if (event === "undo")
    return done.length
      ? { done: done.slice(0, -1), next: [done[done.length - 1], ...next] }
      : h
  if (event === "redo")
    return next.length ? { done: [...done, next[0]], next: next.slice(1) } : h
  return { done: [...done, event], next: [] }
}
export const formats = (ocr: boolean) =>
  ocr
    ? {
        txt: "Plain text",
        md: "Markdown",
        json: "JSON",
        docx: "Editable Word",
        pdf: "Searchable PDF",
      }
    : { png: "Lossless PNG", webp: "Lossless WebP" }
