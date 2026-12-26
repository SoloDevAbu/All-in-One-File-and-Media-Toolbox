import {
  fileType,
  make,
  plan,
  builtins,
  preflight,
  portable,
  type Plan,
  type Step,
} from "../batch/plan"
import type { Preset } from "../batch/store"
import { initial as image } from "../images/recipe"
import { initial as media, changeFormat } from "../media/plan"
import { defaults } from "../documents/plan"

export type Drop = {
  id: number
  name: string
  count: number
  size: number
  kinds: [string, string][]
  automatic: boolean
}
export const types = [
  "Image",
  "Video",
  "Audio",
  "PDF",
  "Document",
  "Archive",
  "Other",
  "Mixed",
]
export type Action = {
  id: string
  label: string
  types: string[]
  recipe: Plan
}
const picture = (tool: "resize" | "convert") =>
  plan({ kind: "image", edit: { ...image(tool), keepFolders: false } })
const sound = (tool: string, format?: string) =>
  plan({
    kind: "media",
    edit: { ...media(tool), ...(format ? changeFormat(format) : {}) },
    merge: false,
    watermark: false,
  })
const pdf = (mode: string) =>
  plan({ kind: "pdf", mode, dpi: 144, ranges: "", quality: 80, lossy: false })
const action = (
  id: string,
  label: string,
  kinds: string,
  recipe: Plan | Step,
): Action => ({
  id,
  label,
  types: kinds.split(" "),
  recipe: "steps" in recipe ? recipe : plan(recipe),
})
export const actions = [
  action("compress", "Compress to WebP", "Image", make("image")),
  action("resize", "Fit within 1920 × 1080", "Image", picture("resize")),
  action("png", "Convert to PNG", "Image", picture("convert")),
  action("cutout", "Remove background", "Image", make("cutout")),
  action("text", "Extract text · OCR", "Image PDF", {
    kind: "ocr",
    format: "txt",
    flags: 12,
    pages: "",
    best: false,
  }),
  action(
    "clean",
    "Remove metadata",
    "Image Video Audio PDF Document",
    make("metadata"),
  ),
  action("video", "Compress to 1080p", "Video", builtins["1080p video"]),
  action("mp4", "Convert to MP4", "Video", sound("videoConvert")),
  action("extractAudio", "Extract MP3", "Video", builtins["Extract MP3 audio"]),
  action("wav", "Convert to WAV", "Audio", sound("audioConvert", "wav")),
  action("audio", "Compress to MP3", "Audio", sound("audioCompress")),
  action("volume", "Boost 3 dB · MP3", "Audio", sound("audioVolume")),
  action("pdf", "Compress PDF", "PDF", make("pdf")),
  action("merge", "Merge PDFs", "PDF", pdf("merge")),
  action("split", "Split into pages", "PDF", pdf("split")),
  action("ocr", "Searchable PDF", "PDF Image", make("ocr")),
  action("document", "Convert to PDF", "Document", {
    kind: "document",
    edit: { ...defaults, format: "pdf" },
  }),
  action("plain", "Extract text", "Document", make("document")),
  action("unpack", "Extract archive", "Archive", make("extract")),
  action("zip", "Create ZIP", types.join(" "), make("archive")),
  action("copies", "Numbered copies", types.join(" "), {
    kind: "rename",
    pattern: "{n}-{name}",
  }),
  action("hash", "SHA-256 report", types.join(" "), make("checksum")),
]
export function classify(drop: Drop) {
  const kinds = new Set(
    drop.kinds.map(([ext, signature]) => {
      const kind = fileType(ext)
      if (signature === "PDF" && kind !== "PDF") return "Other"
      if (
        signature === "ZIP container" &&
        !["Archive", "Document"].includes(kind)
      )
        return "Other"
      if (
        !signature.includes("(") &&
        !["Unknown", "ZIP container", "PDF"].includes(signature) &&
        kind !== "Image" &&
        ext !== "gif"
      )
        return "Other"
      return kind
    }),
  )
  return kinds.size === 1 ? [...kinds][0] : "Mixed"
}
export function compatible(p: Plan, d: Drop) {
  return (
    !p.steps.some(
      (s, i) =>
        (s.kind === "media" &&
          (s.watermark || (s.merge && !i && d.count < 2))) ||
        (s.kind === "pdf" && s.mode === "merge" && !i && d.count < 2),
    ) &&
    !preflight(
      p,
      d.kinds.map((k) => k[0]),
    ).some((s) => s.message)
  )
}
export function choices(
  drop: Drop | undefined,
  saved: Preset[],
  stars: string[],
) {
  const type = drop ? classify(drop) : ""
  const list = actions.filter(
    (a) => !drop || (a.types.includes(type) && compatible(a.recipe, drop)),
  )
  const items = list.map((a) => ({
    ...a,
    group: stars.includes(a.id) ? "Favorite" : "Quick action",
  }))
  for (const s of saved.slice().sort((a, b) => b.recent - a.recent)) {
    try {
      portable(s.plan, s.name)
    } catch {
      continue
    }
    if (
      s.plan.steps.some((x) => x.kind === "media" && x.watermark) ||
      (drop && !compatible(s.plan, drop))
    )
      continue
    items.push({
      id: "preset:" + s.id,
      label: s.name,
      types: [],
      recipe: s.plan,
      group: s.favorite ? "Favorite" : s.recent ? "Recent" : "Preset",
    })
  }
  const rank = ["Favorite", "Quick action", "Recent", "Preset"]
  return items.sort((a, b) => rank.indexOf(a.group) - rank.indexOf(b.group))
}
export const shortcutDefaults = [
  "CommandOrControl+Shift+M",
  "CommandOrControl+Shift+D",
  "CommandOrControl+Shift+J",
  "CommandOrControl+Alt+K",
]
export const initial = {
  enabled: false,
  pin: true,
  width: 344,
  opacity: 100,
  remember: true,
  collapse: true,
  background: false,
  minimize: false,
  startup: false,
  notify: false,
  tray: false,
  automatic: false,
  stars: ["compress", "zip"],
  keys: ["", "", "", ""],
  defaults: {} as Record<string, string>,
}
export type Preferences = typeof initial
export function automatic(p: Preferences, drop: Drop) {
  if (drop.automatic !== true || p.automatic !== true) return
  return choices(drop, [], p.stars).find(
    (x) => x.id === p.defaults[classify(drop)],
  )
}
