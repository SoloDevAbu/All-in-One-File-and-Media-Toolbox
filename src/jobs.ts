import { invoke } from "@tauri-apps/api/core"
import { active, type Job } from "./model"

const listeners = new Set<() => void>()
export const subscribe = (notify: () => void) => {
  listeners.add(notify)
  return () => {
    listeners.delete(notify)
  }
}
let version = 0
let outstanding = 0
let pending = false
// Only a bounded recent-session view lives here. Durable history is paged.
type Recent = Pick<Job, "id" | "source" | "status">
let history: Recent[] = []
export function jobHistory() {
  return history
}
export let paused = false
export function setPaused(value: boolean) {
  paused = value
  notify()
}
export const totals = {
  input: 0,
  output: 0,
  completed: 0,
  failed: 0,
  cancelled: 0,
  progress: 0,
  duration: 0,
}
export function failedJobs() {
  return [...failed]
    .map((id) => records.get(id)!)
    .filter((j) => j.status === "Failed")
}
export function moved(id: number, target: number) {
  const i = order.indexOf(id),
    j = order.indexOf(target)
  if (i >= 0 && j >= 0) {
    order.splice(i, 1)
    order.splice(j, 0, id)
    notify()
  }
}
const records = new Map<number, Job>()
const failed = new Set<number>()
export const hasFailures = () => failed.size > 0
const finished = new Set<number>()
let order: number[] = []
const images = {
  count: 0,
  completed: 0,
  failed: 0,
  cancelled: 0,
  progress: 0,
  input: 0,
  output: 0,
}
const media = { ...images }
export const imageSummary = () => images
export const mediaSummary = () => media
const started = new Map<number, number>()
export function remaining(job: Job) {
  const t = started.get(job.id)
  if (!t || job.progress < 4 || job.progress >= 96) return ""
  return (
    " · ~" +
    Math.max(
      1,
      Math.round(
        (((Date.now() - t) / 1000) * (100 - job.progress)) / job.progress,
      ),
    ) +
    "s left"
  )
}
function tally(job: Job, delta: number) {
  totals.progress += delta * (active(job) ? job.progress : 100)
  if (!active(job)) {
    totals.duration += delta * (job.duration ?? 0)
    if (job.status === "Completed") {
      totals.completed += delta
      if (job.output?.path) {
        totals.input += delta * (job.output.input_bytes ?? 0)
        totals.output += delta * (job.output.output_bytes ?? 0)
      }
    }
    if (job.status === "Failed") totals.failed += delta
    if (job.status === "Cancelled") totals.cancelled += delta
  }
  const op = job.options.operation.tool
  if (op !== "media" && op !== "image") return
  const summary = op === "image" ? images : media
  if (delta === 1 && op === "media") {
    if (job.status === "Running" && !started.has(job.id))
      started.set(job.id, Date.now())
    else if (!active(job)) started.delete(job.id)
  }
  summary.count += delta
  summary.progress += delta * (active(job) ? job.progress : 100)
  if (job.status === "Failed") summary.failed += delta
  if (job.status === "Cancelled") summary.cancelled += delta
  if (job.status === "Completed") {
    summary.completed += delta
    summary.input += delta * (job.output?.input_bytes ?? 0)
    summary.output += delta * (job.output?.output_bytes ?? 0)
  }
}
function discard(id: number) {
  const job = records.get(id)
  if (job) tally(job, -1)
  records.delete(id)
}
let storageError = false
const notify = () => {
  version++
  for (const listener of listeners) listener()
}

export const jobVersion = () => version
export const jobCount = () => outstanding
export const jobError = () => storageError
export const jobLength = () => order.length
export const jobAt = (index: number) =>
  records.get(order[order.length - 1 - index])!
export const isDraining = () => pending
export function clearJobs(past: boolean) {
  if (past) {
    history = []
  } else {
    for (const id of finished) discard(id)
    finished.clear()
    failed.clear()
    order = order.filter((id) => records.has(id))
  }
  notify()
}

// One immutable snapshot per job, with a single notification per IPC page.
let monitor: ((jobs: Job[], more: boolean) => void) | undefined
export function monitorJobs(callback: typeof monitor) {
  monitor = callback
}
export function applyJobs(jobs: Job[], more: boolean) {
  pending = more
  const completed: Recent[] = []
  let newest = 0
  let stamp = 0
  for (const job of jobs) {
    const old = records.get(job.id)
    if (!old) order.push(job.id)
    if (old && active(old)) outstanding--
    if (old) tally(old, -1)
    tally(job, 1)
    records.set(job.id, job)
    if (active(job)) outstanding++
    else {
      finished.add(job.id)
      if (job.status !== "Completed") failed.add(job.id)
      if (!stamp) stamp = Math.max(Date.now(), (jobHistory()[0]?.id ?? 0) + 1)
      // Only the latest 50 session entries are shown. Preserve every
      // terminal job in the queue and the durable IndexedDB writer.
      completed[newest++ % 50] = {
        source: job.source,
        status: job.status,
        id: stamp++,
      }
    }
  }
  if (completed.length) {
    const offset = newest % completed.length
    history = [...completed.slice(offset), ...completed.slice(0, offset)]
      .reverse()
      .concat(jobHistory().slice(0, 50 - completed.length))
  }
  if (finished.size > 16384) {
    for (const id of finished) {
      if (finished.size <= 15000) break
      discard(id)
      finished.delete(id)
      failed.delete(id)
    }
    order = order.filter((id) => records.has(id))
  }
  notify()
  monitor?.(jobs, more)
}

let draining = false
export const writingHistory = () => draining
let requested = false
// Wake on an edge, then pull only while there is work, with one request in flight.
export async function drainJobs() {
  requested = true
  if (draining) return
  draining = true
  try {
    do {
      requested = false
      const start = performance.now()
      const page = await invoke<{ jobs: Job[]; more: boolean }>("read_jobs")
      if (page.jobs.length || page.more || pending)
        applyJobs(page.jobs, page.more)
      // Overlap the frame budget with persistence. One transaction and one
      // IPC page at most, even if IndexedDB stalls or the queue stays busy.
      const delay = 24 - (performance.now() - start)
      await Promise.all([
        page.jobs.some((j) => !active(j)) && persist(page.jobs),
        (page.more || requested) &&
          delay > 0 &&
          new Promise((resolve) => setTimeout(resolve, delay)),
      ])
    } while (pending || requested)
  } finally {
    draining = false
  }
}

async function persist(jobs: Job[]) {
  let failed = false
  try {
    await (await import("./batch/store")).record(jobs)
  } catch {
    failed = true
  }
  if (storageError !== failed) {
    storageError = failed
    notify()
  }
}
