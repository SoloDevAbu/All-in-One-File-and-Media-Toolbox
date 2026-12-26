import { isTauri } from "@tauri-apps/api/core"
import { useEffect, useRef, useState } from "react"

export const desktop = isTauri()
export const themes = ["System", "Light", "Dark"] as const
export type Settings = {
  theme: (typeof themes)[number]
  limit: number
  overwrite: boolean
  suffix: string
}
export const defaults: Settings = {
  theme: "System",
  limit: 2,
  overwrite: false,
  suffix: "-processed",
}
export type Info = {
  path: string
  name: string
  size: number
  format: string
  modified: number | null
  dimensions?: [number, number] | null
  image: boolean
  readonly?: boolean
  local?: File
}
export type Selection = { files: Info[]; errors: string[] }
export type Options = {
  operation:
    | {
        tool: "workflow"
        ticket: { index: number; steps: number; group: string }
      }
    | { tool: "vision"; edit: import("./vision/plan").Edit }
    | { tool: "rename" }
    | { tool: "metadata"; edit: import("./filetools/Metadata").MetadataEdit }
    | { tool: "archive"; edit: import("./filetools/Archive").ArchiveEdit }
    | { tool: "document"; edit: import("./documents/plan").Edit }
    | { tool: "pdf"; edit: import("./pdf/plan").Edit }
    | { tool: "media"; edit: import("./media/plan").Edit }
    | { tool: "image"; edit: import("./images/recipe").Recipe }
    | { tool: "info" }
    | { tool: "convert"; format: string }
    | { tool: "checksum"; algorithm: string }
  directory: string | null
  suffix: string
  overwrite: boolean
  report: boolean
}
export type Job = {
  id: number
  batch?: number
  duration?: number
  source: string
  options: Options
  progress: number
  status: "Queued" | "Running" | "Completed" | "Cancelled" | "Failed"
  output?: {
    path: string | null
    value: string
    input_bytes?: number
    output_bytes?: number
  }
  error?: string
}
export const active = (job: Job) =>
  job.status === "Running" || job.status === "Queued"

export function useLocal<T>(
  key: string,
  initial: T,
  validate: (value: T) => boolean,
) {
  const [error, setError] = useState(false)
  const [value, setValue] = useState<T>(() => {
    try {
      const saved = JSON.parse(localStorage.getItem(key) ?? "null")
      return saved && validate(saved) ? saved : initial
    } catch {
      return initial
    }
  })
  // Avoid creating or rewriting the storage database on every launch.
  const persisted = useRef(value)
  useEffect(() => {
    if (persisted.current === value) return
    try {
      localStorage.setItem(key, JSON.stringify(value))
      persisted.current = value
      setError(false)
    } catch {
      setError(true)
    }
  }, [key, value])
  return [value, setValue, error] as const
}
export function validSettings(s: Settings) {
  return (
    themes.includes(s.theme) &&
    [1, 2, 3, 4].includes(s.limit) &&
    typeof s.overwrite === "boolean" &&
    typeof s.suffix === "string" &&
    /^[\w-]{0,32}$/.test(s.suffix)
  )
}
export function size(bytes: number) {
  if (bytes < 1024) return bytes + " B"
  const power = Math.min(4, Math.floor(Math.log(bytes) / Math.log(1024)))
  return (
    (bytes / 1024 ** power).toFixed(1) +
    " " +
    ["B", "KiB", "MiB", "GiB", "TiB"][power]
  )
}
export function displayPath(path: string) {
  return path.replace(/^\\\\\?\\/, "")
}
export function fileName(path: string) {
  return path.split(/[\\/]/).pop()
}
export function browserFiles(files: File[]): Selection {
  const errors: string[] = []
  if (files.length > 16384)
    return { files: [], errors: ["Choose up to 16,384 files at a time."] }
  return {
    errors,
    files: files.map((f) => ({
      name: f.name,
      local: f,
      path: f.webkitRelativePath || f.name,
      size: f.size,
      modified: f.lastModified / 1000,
      format: f.type || "Unknown",
      image: /^image\/(png|jpeg|webp)$/.test(f.type),
    })),
  }
}
