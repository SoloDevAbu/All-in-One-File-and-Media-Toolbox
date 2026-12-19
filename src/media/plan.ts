import type { Box } from "../images/recipe"
export type Meta = {
  duration: number
  width: number
  height: number
  fps: number
  video: string
  audio: string[]
  subtitles: string[]
  format: string
  rate: number
}
export const movies = {
  mp4: [
    ["auto", "h264", "hevc", "mpeg4", "copy"],
    ["aac", "none"],
  ],
  mov: [
    ["auto", "h264", "hevc", "mpeg4", "copy"],
    ["aac", "none"],
  ],
  m4v: [
    ["auto", "h264", "hevc", "mpeg4", "copy"],
    ["aac", "none"],
  ],
  mkv: [
    ["auto", "h264", "hevc", "mpeg4", "vp9", "vp8", "copy"],
    ["aac", "opus", "mp3", "flac", "none"],
  ],
  webm: [
    ["vp9", "vp8", "copy"],
    ["opus", "none"],
  ],
  avi: [
    ["mpeg4", "copy"],
    ["mp3", "pcm_s16le", "none"],
  ],
  mpeg: [
    ["mpeg2video", "copy"],
    ["mp2", "none"],
  ],
} as const
export const sound = {
  mp3: "mp3",
  wav: "pcm_s16le",
  flac: "flac",
  m4a: "aac",
  aac: "aac",
  ogg: "opus",
  opus: "opus",
  aiff: "pcm_s16be",
}
export const videoFormats = Object.keys(movies)
export const audioFormats = Object.keys(sound)
export const presets = {
  "Maximum Quality": [95, 256],
  Balanced: [75, 128],
  "Maximum Compression": [27, 64],
  "Web Optimized": [60, 96],
  "Social Media": [68, 128],
} as const
export const codecName: Record<string, string> = {
  auto: "Auto · H.264 or MPEG-4",
  h264: "H.264 · Hardware",
  hevc: "HEVC · Hardware",
  mpeg4: "MPEG-4 · Software",
  mpeg2video: "MPEG-2",
  vp8: "VP8",
  vp9: "VP9",
  copy: "Stream copy",
  none: "Mute",
  pcm_s16le: "PCM",
  pcm_s16be: "PCM",
}
export const mux = (f: string) => movies[f as keyof typeof movies]
export const isMerge = (id: string) =>
  ["videoMerge", "audioMerge", "sequence"].includes(id)
export const isSound = (id: string) =>
  id.startsWith("audio") || id === "extract"
export const initial = (id: string) => {
  const frame = id.endsWith("Frame")
  const gif =
    id === "sequence" ||
    id === "makeGif" ||
    (id.startsWith("gif") && id !== "gifVideo" && !frame)
  const format = frame ? "png" : gif ? "gif" : isSound(id) ? "mp3" : "mp4"
  return {
    format,
    video: gif ? "gif" : frame ? "png" : "auto",
    audio:
      gif || frame || id === "videoMute" || id === "gifVideo"
        ? "none"
        : isSound(id)
          ? "mp3"
          : "aac",
    mode: "balanced",
    quality: 75,
    bitrate: 0,
    audioRate: id === "audioCompress" ? 96 : 128,
    targetMb: 0,
    width:
      id === "makeGif" || id === "gifResize"
        ? 480
        : id === "videoResize"
          ? 1280
          : 0,
    height: 0,
    fps: id === "makeGif" ? 12 : id === "sequence" ? 4 : 0,
    track: 0,
    subtitles: false,
    start: 0,
    end: 0,
    speed: id.endsWith("Speed") ? 1.25 : 1,
    crop: null as Box | null,
    rotation: id === "videoRotate" ? 90 : 0,
    flipX: false,
    flipY: false,
    gain: id === "audioVolume" ? 3 : 0,
    normalize: id === "audioNormalize",
    fadeIn: id === "audioFade" ? 0.5 : 0,
    fadeOut: id === "audioFade" ? 0.5 : 0,
    sampleRate: id === "audioRate" ? 44100 : 0,
    channels: id === "audioChannels" ? 1 : 0,
    colors: id === "gifCompress" ? 96 : 256,
    loops: 0,
    dither: true,
    sequence: id === "sequence",
    extra: [] as string[],
    text: "",
    logo: null as string | null,
    pattern: "{name}{suffix}",
    parts: id.endsWith("Split") ? 2 : 1,
  }
}
export type Edit = ReturnType<typeof initial>
export function changeFormat(f: string): Partial<Edit> {
  const codecs = mux(f)
  return {
    format: f,
    video: codecs?.[0][0] ?? "",
    audio: codecs?.[1][0] ?? sound[f as keyof typeof sound] ?? "none",
    subtitles: false,
    sampleRate: 0,
  }
}
export function compatible(f: string, meta?: Meta) {
  if (!meta) return false
  const m = meta.video
  if (f === "mkv") return true
  if (f === "webm") return ["vp8", "vp9", "av1"].includes(m)
  if (f === "avi") return ["mpeg4", "mjpeg"].includes(m)
  if (f === "mpeg") return ["mpeg1video", "mpeg2video"].includes(m)
  return ["h264", "hevc", "mpeg4", "av1"].includes(m)
}
export function canCopyAudio(f: string, a: string) {
  if (f === "mkv") return true
  if (f === "webm") return ["opus", "vorbis"].includes(a)
  if (f === "avi") return ["mp3", "pcm_s16le"].includes(a)
  if (f === "mpeg") return a === "mp2"
  return ["aac", "mp3", "alac"].includes(a)
}
export function duration(e: Edit, m: Meta) {
  return Math.max(0, ((e.end || m.duration) - e.start) / e.speed)
}
export function estimate(e: Edit, m: Meta, bytes: number) {
  const seconds = duration(e, m)
  if (
    !seconds ||
    e.format === "gif" ||
    e.format === "png" ||
    e.audio === "flac"
  )
    return null
  if (e.video === "copy") return (bytes * seconds) / m.duration
  if (e.targetMb) return e.targetMb * 1e6
  const b =
    e.audio === "none" || !m.audio.length
      ? 0
      : e.audio.startsWith("pcm")
        ? ((e.channels || 2) * (e.sampleRate || m.rate) * 16) / 1000
        : e.audioRate
  const v = mux(e.format)
    ? e.bitrate ||
      Math.max(
        128,
        ((e.width || m.width) *
          (e.height || m.height) *
          (e.fps || m.fps) *
          (0.015 + 0.19 * (e.quality / 100) ** 2)) /
          1000,
      )
    : 0
  return Math.round(seconds * (v + b) * 125)
}
export function stamp(seconds: number) {
  const s = Math.round(seconds * 100)
  return (
    [
      Math.floor(s / 360000),
      Math.floor(s / 6000) % 60,
      Math.floor(s / 100) % 60,
    ]
      .map((x) => String(x).padStart(2, "0"))
      .join(":") +
    "." +
    String(s % 100).padStart(2, "0")
  )
}
