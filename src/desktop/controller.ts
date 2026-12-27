// Only the main WebView subscribes to the queue or writes history. The drop
// window gets a small presentation model and sends back action identifiers.
import { invoke } from "@tauri-apps/api/core"
import {
  automatic,
  choices,
  classify,
  initial,
  type Drop,
  type Preferences,
} from "./actions"
import { active, desktop, type Job } from "../model"
import { jobCount, monitorJobs, paused, setPaused, subscribe } from "../jobs"
import { presets, remember, save, type Preset } from "../batch/store"
import { portable } from "../batch/plan"

export type Page =
  | "Settings"
  | "Processing Queue"
  | "archiveExtract"
  | "rename"
  | "batch"
  | "presets"
export type Message = {
  key: string
  message?: string
  position?: number[]
} & Partial<Drop>
export type Snapshot = {
  expanded: boolean
  pin: boolean
  theme: string
  opacity: number
  name: string
  detail: string
  id: number
  status: string
  error: boolean
  progress: number
  running: boolean
  drag: boolean
  output: boolean
  queue: number
  paused: boolean
  list?: { id: string; label: string; group: string }[]
}
const storage = "desktop.v1"
const point = "desktop.position"
const config = (): Preferences => {
  try {
    return { ...initial, ...JSON.parse(localStorage.getItem(storage) || "{}") }
  } catch {
    return initial
  }
}
export const supported = /Mac|Win/.test(navigator.platform)
export const get = () => prefs
let prefs = config()
let saved: Preset[] = []
let position: number[] | undefined
try {
  if (prefs.remember)
    position = JSON.parse(localStorage.getItem(point) || "null") ?? undefined
} catch {
  /* fallback to primary work area */
}
let navigate: (page: Page) => void
let fail: (reason: unknown) => void
let drag = false,
  expanded = false,
  shown = false,
  started = false
let drop: Drop | undefined
let message = "",
  error = false,
  output = "",
  current = 0,
  focus = "",
  reading = 0
let timer: number | undefined,
  collapse: number | undefined,
  move: number | undefined,
  refresh: number | undefined
let batch:
  | {
      id: number
      count: number
      done: number
      failed: number
      cancelled: number
      sum: number
      progress: Map<number, number>
      name: string
    }
  | undefined
let list: ReturnType<typeof choices> | undefined
let theme = "System"
export const call = (kind: string, data: Record<string, unknown> = {}) =>
  invoke<void>("desktop", { request: { kind, ...data } })
function notify() {
  window.dispatchEvent(new Event("desktop-settings"))
}
function report(e: unknown) {
  error = true
  message = String(e)
  if (!shown) fail(e)
  publish()
}
function invalidateChoices() {
  list = undefined
}
// Avoid sorting and validating up to 500 presets on hidden panel updates.
function currentChoices() {
  if (list) return list
  list = choices(drop, saved, prefs.stars)
  const preferred = focus || (drop ? prefs.defaults[classify(drop)] : "")
  if (preferred)
    list.sort((a, b) => Number(b.id === preferred) - Number(a.id === preferred))
  return list
}
function publish(progressOnly = false) {
  if (!shown) return
  const s: Snapshot = {
    expanded,
    pin: prefs.pin,
    opacity: prefs.opacity,
    theme,
    name: drop?.name ?? "",
    detail: drop
      ? classify(drop) +
        " · " +
        drop.count +
        " file" +
        (drop.count === 1 ? "" : "s") +
        " · " +
        (drop.size / 1048576).toFixed(2) +
        " MB"
      : "",
    id: drop?.id ?? 0,
    drag,
    status: message,
    error,
    queue: jobCount(),
    paused,
    running: !!batch,
    progress: batch ? Math.floor(batch.sum / batch.count) : -1,
    output: !!output,
    list:
      progressOnly || !expanded
        ? undefined
        : currentChoices().map(({ id, label, group }) => ({
            id,
            label,
            group: focus === id ? "Selected" : group,
          })),
  }
  void call("update", { snapshot: s }).catch(fail)
}
function schedule() {
  if (!shown || timer !== undefined) return
  timer = window.setTimeout(() => {
    timer = undefined
    publish(true)
  }, 90)
}
async function open(wide: boolean) {
  clearTimeout(collapse)
  expanded = wide
  if (!wide) invalidateChoices()
  const { width, opacity, pin } = prefs
  shown = true
  try {
    await call("display", {
      expanded,
      width,
      opacity,
      pin,
      position: position ?? null,
    })
    publish()
  } catch (e) {
    shown = false
    throw e
  }
}
async function hide() {
  clearTimeout(collapse)
  shown = false
  await call("hide")
}
function later() {
  clearTimeout(collapse)
  if (prefs.collapse && !drop && !drag && !batch && shown && expanded)
    collapse = window.setTimeout(() => void open(false).catch(report), 5000)
}
async function configure(p: Preferences) {
  if (!desktop) return
  const favorites = saved
    .filter((x) => x.favorite)
    .slice(0, 12)
    .map((x) => [x.id, x.name])
  await call("configure", {
    background: p.background,
    minimize: p.minimize,
    tray: supported && (p.enabled || p.tray || p.keys.some(Boolean)),
    startup: p.startup !== prefs.startup ? p.startup : null,
    keys: p.keys,
    favorites,
  })
}
export async function apply(p: Preferences) {
  const enabled = prefs.enabled
  await configure(p)
  localStorage.setItem(storage, JSON.stringify(p))
  prefs = p
  if (!prefs.remember) localStorage.removeItem(point)
  invalidateChoices()
  notify()
  if (!desktop) return
  if (p.enabled) await open(enabled && expanded)
  else if (shown) {
    drop = undefined
    focus = ""
    reading = 0
    invalidateChoices()
    await call("clear")
    await hide()
  }
}
async function toggle(wide = false) {
  const enable = wide || !shown
  if (prefs.enabled !== enable) await apply({ ...prefs, enabled: enable })
  else if (enable) await open(wide)
  else await hide()
  if (wide && !expanded) await open(true)
}
async function run(id: string) {
  const item = currentChoices().find((x) => x.id === id)
  if (!drop || batch || !item)
    throw Error("Choose an available action for these files")
  const { recipe, label } = item
  portable(recipe, label)
  const source = drop
  const grouped = recipe.steps.some(
    (s) =>
      (s.kind === "archive" && s.format !== "gz") ||
      (s.kind === "media" && s.merge) ||
      (s.kind === "pdf" && ["merge", "images"].includes(s.mode)),
  )
  const token =
    Date.now() * 1000 + (crypto.getRandomValues(new Uint16Array(1))[0] % 1000)
  batch = {
    id: token,
    count: grouped ? 1 : drop.count,
    done: 0,
    failed: 0,
    cancelled: 0,
    sum: 0,
    progress: new Map(),
    name: label,
  }
  remember(token, recipe)
  message = "Preparing " + label
  drop = undefined
  focus = ""
  error = false
  invalidateChoices()
  publish()
  try {
    await call("start", { id: source.id, batch: token, plan: recipe })
  } catch (e) {
    batch = undefined
    throw e
  }
  const preset = saved.find((p) => "preset:" + p.id === id)
  if (preset) await save({ ...preset, recent: Date.now() })
}
function observe(jobs: Job[], more: boolean) {
  let finished = false
  for (const j of jobs) {
    if (j.output?.path && j.status === "Completed") output = j.output.path
    if (!batch || j.batch !== batch.id) continue
    const value = active(j) ? j.progress : 100
    batch.sum += value - (batch.progress.get(j.id) ?? 0)
    if (active(j)) batch.progress.set(j.id, value)
    else {
      batch.progress.delete(j.id)
      batch.done++
      if (j.status === "Failed") {
        batch.failed++
        message = j.error || "Check the queue"
        error = true
      }
      if (j.status === "Cancelled") batch.cancelled++
    }
    if (!error) message = batch.name + " · " + batch.done + "/" + batch.count
    if (batch.done === batch.count) {
      if (!error)
        message = batch.cancelled
          ? "Cancelled · " + batch.cancelled
          : "Completed · " + batch.done + " of " + batch.count
      batch = undefined
      finished = true
      later()
    }
  }
  if (
    !more &&
    !jobCount() &&
    jobs.length &&
    jobs.some((j) => !active(j)) &&
    !batch
  ) {
    if (prefs.notify && !drop) {
      if (!finished) {
        error = jobs.some((j) => j.status === "Failed")
        message = error ? "Check failed jobs" : "Queue finished"
      }
      if (!shown)
        void open(false)
          .then(() => {
            collapse = window.setTimeout(() => {
              if (!prefs.enabled && !expanded && !drag)
                void hide().catch(report)
            }, 5000)
          })
          .catch(report)
    }
  }
  schedule()
}

async function action(e: Message) {
  const k = e.key
  if (k === "moved" && e.position && shown) {
    position = e.position
    clearTimeout(move)
    move = window.setTimeout(() => {
      if (prefs.remember) localStorage.setItem(point, JSON.stringify(position))
      if (shown) void call("fit").catch(report)
    }, 350)
    return
  }
  if (k === "closed") {
    clearTimeout(collapse)
    clearTimeout(move)
    shown = expanded = drag = false
    clearTimeout(timer)
    timer = undefined
    invalidateChoices()
    return
  }
  if (k === "ready") {
    publish()
    return
  }
  if (k === "scale" && shown) return open(expanded)
  if (k === "enter") {
    drag = true
    clearTimeout(collapse)
    publish()
    return
  }
  if (k === "leave") {
    drag = false
    publish()
    later()
    return
  }
  if (k === "reading") {
    reading = e.id!
    drag = false
    drop = undefined
    error = false
    message = "Checking files…"
    invalidateChoices()
    await open(true)
    return
  }
  if (k === "error") {
    drag = false
    reading = 0
    report(e.message)
    return
  }
  if (k === "drop") {
    if (e.id !== reading || e.id! <= current) return
    reading = 0
    current = e.id!
    drop = e as Drop
    error = false
    message = ""
    invalidateChoices()
    publish()
    const auto = automatic(prefs, drop)
    if (auto && !batch && !focus) await run(auto.id)
    return
  }
  if (k.startsWith("run:")) {
    const [, id, ...key] = k.split(":")
    if (Number(id) !== drop?.id) return
    return run(key.join(":"))
  }
  if (k.startsWith("favorite:")) {
    focus = "preset:" + k.slice(9)
    invalidateChoices()
    message = currentChoices().some((a) => a.id === focus)
      ? "Drop files to use this favorite"
      : "Choose compatible files"
    return toggle(true)
  }
  if (k.startsWith("choose:")) {
    focus = k.slice(7)
    return call("browse")
  }
  if (k === "browse") return call("browse")
  if (k === "main") return call("toggleMain")
  if (k === "open") return call("main")
  if (k === "quit") return call("quit")
  if (k === "toggle") return toggle()
  if (k === "quick") return toggle(true)
  if (k === "pin") return apply({ ...prefs, enabled: true, pin: !prefs.pin })
  if (k === "hide") return apply({ ...prefs, enabled: false })
  if (k === "expand" || k === "collapse") return open(k === "expand")
  if (k === "clear") {
    drop = undefined
    reading = 0
    message = ""
    focus = ""
    invalidateChoices()
    publish()
    await call("clear")
    later()
    return
  }
  if (k === "cancel" && batch) return call("cancel", { batch: batch.id })
  if (k === "pause") {
    const next = !paused
    await invoke("automation", { request: { kind: "pause", paused: next } })
    setPaused(next)
    return
  }
  if (k === "settings" || k === "queue") {
    navigate(k === "queue" ? "Processing Queue" : "Settings")
    return call("main")
  }
  if (["batch", "rename", "inspect"].includes(k) && drop) {
    const id = drop.id
    drop = undefined
    invalidateChoices()
    publish()
    navigate(
      k === "inspect" ? "archiveExtract" : k === "rename" ? "rename" : "batch",
    )
    return call("transfer", { id })
  }
  if (k === "output") {
    if (output)
      return invoke("automation", {
        request: { kind: "reveal", path: output, select: false },
      })
    try {
      await call("folder")
    } catch {
      navigate("Settings")
      await call("main")
      throw Error("Choose an output folder or finish a job first.")
    }
  }
}
export function dispatch(e: Message) {
  void action(e).catch(report)
}
export function changeTheme(value: string) {
  theme = value
  publish()
}
export async function start(
  go: typeof navigate,
  onError: typeof fail,
  value: string,
) {
  navigate = go
  fail = onError
  theme = value
  if (started) return
  started = true
  monitorJobs(observe)
  subscribe(schedule)
  window.addEventListener("presets-changed", () => {
    clearTimeout(refresh)
    refresh = window.setTimeout(() => {
      void presets()
        .then(async (items) => {
          saved = items
          invalidateChoices()
          publish()
          await configure(prefs)
        })
        .catch(report)
    }, 180)
  })
  try {
    saved = await presets()
  } catch (e) {
    fail(e)
  }
  invalidateChoices()
  try {
    await configure(prefs)
    if (prefs.enabled) await open(false)
  } catch (e) {
    await call("main")
    fail(e)
  }
}
