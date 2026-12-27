import {
  formats,
  initial as image,
  resizeDefaults,
  type Recipe,
} from "../images/recipe"
import {
  initial as media,
  videoFormats,
  audioFormats,
  mux,
  sound,
  type Edit as Media,
} from "../media/plan"
import { defaults as documentEdit } from "../documents/plan"
import type { Options } from "../model"

export type Step =
  | { kind: "image"; edit: Recipe }
  | { kind: "media"; edit: Media; merge: boolean; watermark: boolean }
  | { kind: "document"; edit: typeof documentEdit }
  | {
      kind: "pdf"
      mode: string
      quality: number
      dpi: number
      ranges: string
      lossy: boolean
    }
  | { kind: "archive"; format: string; level: number }
  | { kind: "extract"; limit: number }
  | { kind: "metadata"; action: string }
  | { kind: "ocr"; format: string; flags: number; pages: string; best: boolean }
  | {
      kind: "cutout"
      format: string
      feather: number
      smooth: number
      full: boolean
    }
  | { kind: "rename"; pattern: string }
  | { kind: "filter"; extensions: string }
  | { kind: "checksum"; algorithm: string }
  | { kind: "info" }
export type Plan = {
  version: 1
  pattern: string
  folders: boolean
  stop: boolean
  steps: Step[]
}
export type Kind = Step["kind"]
export const titles: Record<Kind, string> = {
  image: "Resize & convert image",
  media: "Video, audio & GIF",
  document: "Document conversion",
  pdf: "PDF tools",
  archive: "Create archive",
  extract: "Extract archive",
  metadata: "Metadata",
  ocr: "English OCR",
  cutout: "Remove background",
  rename: "Rename copies",
  filter: "Filter outputs",
  checksum: "Checksum report",
  info: "File information",
}
export const pdfModes = [
  "compress",
  "merge",
  "split",
  "raster",
  "images",
  "text",
  "embedded",
  "info",
  "extract",
]
export const documentFormats = [
  "txt",
  "md",
  "docx",
  "pdf",
  "html",
  "png",
  "jpg",
  "csv",
  "tsv",
  "xlsx",
  "ods",
  "json",
  "images",
  "tables",
]
export const archiveFormats = ["zip", "tar", "tar.gz", "gz", "7z"]
export const actions = ["clear", "gps", "personal", "json"]
export const ocrFormats = ["pdf", "txt", "md", "json", "docx"]
export const checksums = ["SHA-256", "SHA-1", "MD5"]
export function make(k: Kind): Step {
  switch (k) {
    case "image":
      return { kind: k, edit: { ...image("compress"), keepFolders: false } }
    case "media":
      return {
        kind: k,
        edit: media("videoCompress"),
        merge: false,
        watermark: false,
      }
    case "document":
      return { kind: k, edit: { ...documentEdit } }
    case "pdf":
      return {
        kind: k,
        mode: "compress",
        quality: 76,
        dpi: 144,
        ranges: "",
        lossy: true,
      }
    case "archive":
      return { kind: k, format: "zip", level: 6 }
    case "extract":
      return { kind: k, limit: 4096 }
    case "metadata":
      return { kind: k, action: "clear" }
    case "ocr":
      return { kind: k, format: "pdf", flags: 12, pages: "", best: false }
    case "cutout":
      return { kind: k, format: "png", smooth: 12, feather: 0, full: false }
    case "filter":
      return { kind: k, extensions: "png jpg jpeg webp" }
    case "rename":
      return { kind: k, pattern: "{name}-{n}" }
    case "checksum":
      return { kind: k, algorithm: "SHA-256" }
    case "info":
      return { kind: k }
  }
}
export function plan(...steps: Step[]): Plan {
  return {
    version: 1,
    pattern: "{name}-processed",
    folders: true,
    stop: false,
    steps,
  }
}
function photo(options: Partial<Recipe>): Step {
  return {
    kind: "image",
    edit: { ...image("compress"), keepFolders: false, ...options },
  }
}
export const builtins: Record<string, Plan> = {
  "Web-optimized images": plan(
    photo({ quality: 76, resize: resizeDefaults }),
    make("metadata"),
  ),
  "Social media images": plan(
    photo({
      format: "jpg",
      background: [255, 255, 255],
      resize: { ...resizeDefaults, width: 1080, height: 1080 },
    }),
  ),
  "Maximum quality images": plan(photo({ lossless: true, quality: 100 })),
  "Email-friendly PDF": plan(make("pdf")),
  "1080p video": plan({
    kind: "media",
    edit: { ...media("videoCompress"), height: 1080 },
    merge: false,
    watermark: false,
  }),
  "Extract MP3 audio": plan({
    kind: "media",
    edit: media("audioExtract"),
    merge: false,
    watermark: false,
  }),
  "Privacy cleanup": plan(make("metadata")),
  "English OCR to searchable PDF": plan(make("ocr")),
  "Transparent product image": plan(
    make("cutout"),
    photo({ format: "png", resize: resizeDefaults }),
  ),
  "Unpack and optimize images": plan(
    make("extract"),
    make("filter"),
    photo({}),
  ),
  "Convert and merge documents": plan(
    { kind: "document", edit: { ...documentEdit, format: "pdf" } },
    {
      kind: "pdf",
      mode: "merge",
      quality: 85,
      dpi: 144,
      ranges: "",
      lossy: false,
    },
    make("pdf"),
  ),
  "Rename, remove GPS and ZIP": plan(
    make("rename"),
    { kind: "metadata", action: "gps" },
    make("archive"),
  ),
}
const still = "png jpg jpeg bmp webp avif ico tif tiff svg".split(" ")
const movie = [...videoFormats, "mpg", "gif"]
const tagged =
  "jpg jpeg png mp4 mov m4a mp3 flac mkv webm wav ogg opus pdf docx pptx xlsx".split(
    " ",
  )
const docs =
  "doc docx odt txt rtf md markdown html htm ppt pptx odp xls xlsx ods csv tsv json pdf".split(
    " ",
  )
export function extension(name: string) {
  return name.includes(".") ? name.split(".").pop()!.toLowerCase() : "(none)"
}
export function fileType(ext: string) {
  return still.includes(ext)
    ? "Image"
    : movie.includes(ext)
      ? "Video"
      : audioFormats.includes(ext)
        ? "Audio"
        : ext === "pdf"
          ? "PDF"
          : docs.includes(ext)
            ? "Document"
            : archiveFormats.includes(ext)
              ? "Archive"
              : "Other"
}
function accepted(s: Step): string[] | null {
  switch (s.kind) {
    case "image":
    case "cutout":
      return still
    case "ocr":
      return [
        ...(s.format === "pdf" ? ["jpg", "jpeg", "png", "webp"] : still),
        "pdf",
      ]
    case "media":
      return audioFormats.includes(s.edit.format)
        ? [...movie, ...audioFormats, "aif"]
        : movie
    case "pdf":
      return s.mode === "images" ? ["jpg", "jpeg", "png", "webp"] : ["pdf"]
    case "document":
      return docs
    case "extract":
      return archiveFormats
    case "metadata":
      return tagged
    default:
      return null
  }
}
export function result(s: Step) {
  switch (s.kind) {
    case "image":
    case "media":
    case "document":
      return s.edit.format === "images"
        ? ""
        : s.edit.format === "tables"
          ? "csv"
          : s.edit.format
    case "archive":
    case "cutout":
    case "ocr":
      return s.format
    case "pdf":
      return s.mode === "raster"
        ? "png"
        : s.mode === "text"
          ? "txt"
          : s.mode === "embedded"
            ? ""
            : s.mode === "info"
              ? "json"
              : "pdf"
    case "info":
      return "json"
    case "checksum":
      return "txt"
    case "extract":
      return ""
    case "metadata":
      return s.action === "json" ? "json" : null
    default:
      return null
  }
}
export function preflight(p: Plan, extensions: string[]) {
  let types = new Set(extensions)
  return p.steps.map((s, i) => {
    const allowed = accepted(s)
    const previous = p.steps[i - 1]
    let message = ""
    if (s.kind === "filter") {
      const include = s.extensions.toLowerCase().trim().split(/\s+/)
      types = new Set(
        types.size ? [...types].filter((x) => include.includes(x)) : include,
      )
      if (!i || !types.size)
        message = "Filter needs matching output from an earlier step"
    } else {
      const bad = [...types].filter((f) => allowed && !allowed.includes(f))
      const fused =
        s.kind === "metadata" &&
        s.action === "clear" &&
        previous?.kind === "image" &&
        !previous.edit.keepExif &&
        !previous.edit.keepProfile
      if (bad.length && !fused)
        message = "Incompatible input · " + bad.slice(0, 4).join(", ")
      if (fused) return { message: "", detail: "Combined with image export" }
      const out = result(s)
      if (out !== null) types = new Set(out ? [out.split(".").pop()!] : [])
    }
    return {
      message,
      detail: types.size
        ? [...types].join(" · ").toUpperCase()
        : "Inspect during processing",
    }
  })
}
function check(
  value: unknown,
  message = "Invalid or unsupported preset",
): asserts value {
  if (!value) throw Error(message)
}
function shape(value: unknown, sample: unknown): void {
  if (sample === null) {
    check(value === null)
    return
  }
  if (Array.isArray(sample)) {
    check(Array.isArray(value) && value.length === sample.length)
    sample.forEach((x, i) => shape(value[i], x))
    return
  }
  if (typeof sample === "object") {
    check(value && typeof value === "object" && !Array.isArray(value))
    const v = value as Record<string, unknown>
    check(Object.keys(v).length === Object.keys(sample).length)
    for (const [k, x] of Object.entries(sample)) {
      check(Object.hasOwn(v, k))
      shape(v[k], x)
    }
  } else
    check(
      typeof value === typeof sample &&
        (typeof value !== "number" || Number.isFinite(value)),
    )
}
const integer = (x: number, min: number, max: number) =>
  Number.isInteger(x) && x >= min && x <= max
const validName = (s: string) =>
  !!s.trim() &&
  new TextEncoder().encode(s).length <= 96 &&
  !/[{}\\/:*?"<>|\x00-\x1f]/.test(
    s.replaceAll("{name}", "").replaceAll("{n}", ""),
  ) &&
  !/[. ]$/.test(s) &&
  !/^(con|prn|aux|nul|com\d|lpt\d)(\.|$)/i.test(s)
export function validate(p: Plan) {
  check(
    p &&
      p.version === 1 &&
      Array.isArray(p.steps) &&
      integer(p.steps.length, 1, 12) &&
      JSON.stringify(p).length <= 16384,
    "Expected 1–12 steps in a version 1 workflow",
  )
  shape({ ...p, steps: [] }, plan())
  check(
    validName(p.pattern),
    "Use a filename with {name} or {n}, without path separators",
  )
  for (const s of p.steps) {
    check(s && Object.hasOwn(titles, s.kind))
    const sample = make(s.kind)
    if (
      (s.kind === "image" || s.kind === "media") &&
      (sample.kind === "image" || sample.kind === "media")
    ) {
      if (s.edit.crop !== null) {
        sample.edit.crop = { x: 0, y: 0, width: 1, height: 1 }
        const b = s.edit.crop
        check(
          b &&
            [b.x, b.y, b.width, b.height].every((v) => integer(v, 0, 16384)) &&
            b.width &&
            b.height,
        )
      }
      if (s.kind === "image" && sample.kind === "image") {
        if (s.edit.resize !== null) sample.edit.resize = resizeDefaults
        if (s.edit.background !== null) sample.edit.background = [0, 0, 0]
        if (s.edit.targetKb !== null) sample.edit.targetKb = 1
      }
    }
    if (s.kind === "document" && sample.kind === "document") {
      check(Array.isArray(s.edit.sheets) && s.edit.sheets.length <= 128)
      sample.edit.sheets = s.edit.sheets.map(() => 0)
    }
    shape(s, sample)
    switch (s.kind) {
      case "rename":
        check(validName(s.pattern))
        break
      case "filter":
        check(/^[a-z0-9 ]{1,128}$/i.test(s.extensions) && s.extensions.trim())
        break
      case "checksum":
        check(checksums.includes(s.algorithm))
        break
      case "metadata":
        check(actions.includes(s.action))
        break
      case "archive":
        check(archiveFormats.includes(s.format) && integer(s.level, 1, 9))
        break
      case "extract":
        check(integer(s.limit, 1, 1048576))
        break
      case "ocr":
        check(
          ocrFormats.includes(s.format) &&
            integer(s.flags, 0, 15) &&
            /^[\d ,\-]{0,4096}$/.test(s.pages),
        )
        break
      case "cutout":
        check(
          ["png", "webp"].includes(s.format) &&
            integer(s.feather, 0, 25) &&
            integer(s.smooth, 0, 100),
        )
        break
      case "pdf":
        check(
          pdfModes.includes(s.mode) &&
            integer(s.quality, 1, 100) &&
            integer(s.dpi, 36, 600) &&
            /^[\d ,\-]{0,4096}$/.test(s.ranges),
        )
        break
      case "document": {
        const e = s.edit
        check(
          documentFormats.includes(e.format) &&
            [",", ";", "\t", "|"].includes(e.delimiter) &&
            ["utf-8", "utf-16le", "windows-1252"].includes(e.encoding) &&
            integer(e.skip, 0, 10000) &&
            integer(e.dpi, 72, 300) &&
            /^[\d ,\-]{0,2047}$/.test(e.ranges) &&
            e.sheets.every(
              (x, i) => integer(x, 0, 127) && (!i || x > e.sheets[i - 1]),
            ),
        )
        break
      }
      case "image": {
        const e = s.edit,
          r = e.resize
        check(
          formats.includes(e.format) &&
            integer(e.quality, 1, 100) &&
            e.pattern === "{name}{suffix}" &&
            !e.keepFolders &&
            Math.abs(e.angle) <= 360 &&
            (e.targetKb === null || integer(e.targetKb, 1, 163840)) &&
            (!e.background || e.background.every((x) => integer(x, 0, 255))) &&
            !(e.format === "jpg" && e.lossless),
        )
        if (r)
          check(
            ["fit", "exact", "fill", "percent"].includes(r.mode) &&
              integer(r.width, 1, 16384) &&
              integer(r.height, 1, 16384) &&
              r.percent >= 0.1 &&
              r.percent <= 1000,
          )
        break
      }
      case "media": {
        const e = s.edit,
          f = e.format
        check(
          [...videoFormats, ...audioFormats, "gif", "png"].includes(f) &&
            !e.text &&
            !e.extra.length &&
            !e.logo &&
            !e.sequence &&
            e.pattern === "{name}{suffix}" &&
            ["power", "balanced", "performance"].includes(e.mode),
        )
        const choices = mux(f)
        check(
          choices
            ? (choices[0] as readonly string[]).includes(e.video) &&
                [...choices[1], "copy"].includes(e.audio)
            : [f, "", "auto"].includes(e.video) &&
                e.audio === (sound[f as keyof typeof sound] ?? "none"),
        )
        check(
          integer(e.quality, 1, 100) &&
            integer(e.width, 0, 8192) &&
            integer(e.height, 0, 8192) &&
            e.width * e.height <= 36000000 &&
            integer(e.audioRate, 32, 320) &&
            integer(e.bitrate, 0, 200000) &&
            e.speed >= 0.5 &&
            e.speed <= 2 &&
            integer(e.parts, 1, 64) &&
            integer(e.track, 0, 127) &&
            [0, 90, 180, 270].includes(e.rotation) &&
            integer(e.colors, 4, 256) &&
            integer(e.loops, -1, 65535) &&
            integer(e.channels, 0, 2) &&
            [0, 8000, 16000, 22050, 24000, 32000, 44100, 48000, 96000].includes(
              e.sampleRate,
            ) &&
            e.start >= 0 &&
            e.start <= 604800 &&
            (!e.end || (e.end > e.start && e.end <= 604800)) &&
            e.gain >= -60 &&
            e.gain <= 24 &&
            e.targetMb >= 0 &&
            e.targetMb <= 100000 &&
            (!e.fps || (e.fps >= 1 && e.fps <= 120)) &&
            [e.fadeIn, e.fadeOut].every((x) => x >= 0 && x <= 600),
        )
        break
      }
    }
  }
}
export function portable(p: Plan, name: string) {
  validate(p)
  check(typeof name === "string" && validName(name))
  check(
    !preflight(p, []).some((x) => x.message),
    "Fix incompatible steps first",
  )
  return { name, plan: p }
}
export function parsePreset(text: string) {
  check(text.length <= 20000)
  const obj = JSON.parse(text)
  check(
    obj &&
      Object.keys(obj).length === 2 &&
      Object.hasOwn(obj, "name") &&
      Object.hasOwn(obj, "plan"),
  )
  return portable(obj.plan, obj.name)
}
export function fromTool(o: Options): Plan | undefined {
  const op = o.operation
  let s: Step
  switch (op.tool) {
    case "info":
      s = make("info")
      break
    case "checksum":
      s = { kind: "checksum", algorithm: op.algorithm }
      break
    case "image":
      s = photo({ ...op.edit, keepFolders: false, pattern: "{name}{suffix}" })
      break
    case "convert":
      s = photo({ format: op.format as Recipe["format"] })
      break
    case "media":
      if (op.edit.logo || op.edit.sequence) return
      s = {
        kind: "media",
        merge: !!op.edit.extra.length,
        watermark: !!op.edit.text,
        edit: { ...op.edit, text: "", extra: [], pattern: "{name}{suffix}" },
      }
      break
    case "document":
      s = { kind: "document", edit: op.edit }
      break
    case "archive":
      if (op.edit.password || op.edit.selected.length) return
      s =
        op.edit.action === "create"
          ? { kind: "archive", format: op.edit.format, level: op.edit.level }
          : op.edit.action === "extract"
            ? { kind: "extract", limit: op.edit.max_mib }
            : make("info")
      if (op.edit.action === "test") return
      break
    case "metadata": {
      const action =
        op.edit.action === "edit"
          ? op.edit.remove?.length === 1 && op.edit.remove[0]
          : op.edit.action
      if (!action || !actions.includes(action)) return
      s = { kind: "metadata", action }
      break
    }
    case "pdf":
      if (!pdfModes.includes(op.edit.mode)) return
      s = {
        kind: "pdf",
        mode: op.edit.mode,
        dpi: op.edit.dpi ?? 144,
        quality: op.edit.quality ?? 85,
        lossy: op.edit.lossy ?? false,
        ranges: op.edit.ranges ?? "",
      }
      break
    case "vision":
      if (
        op.edit.text ||
        op.edit.region ||
        op.edit.strokes?.length ||
        op.edit.backdrop ||
        (op.edit.background && op.edit.background !== "transparent") ||
        op.edit.shift
      )
        return
      s = ["fast", "best"].includes(op.edit.model)
        ? {
            kind: "ocr",
            format: op.edit.format,
            flags: op.edit.flags ?? 12,
            pages: op.edit.pages ?? "",
            best: op.edit.model === "best",
          }
        : {
            kind: "cutout",
            format: op.edit.format,
            full: op.edit.model === "full",
            feather: op.edit.feather ?? 0,
            smooth: op.edit.smooth ?? 12,
          }
      break
    default:
      return
  }
  const p = plan(s)
  p.pattern = "{name}" + o.suffix
  if (op.tool === "image" || op.tool === "media") {
    p.pattern = op.edit.pattern
      .replaceAll("{suffix}", o.suffix)
      .replaceAll("{format}", op.edit.format)
    if (op.tool === "image") p.folders = op.edit.keepFolders
  }
  try {
    validate(p)
    return p
  } catch {
    return
  }
}
