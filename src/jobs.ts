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
let history: Job[] = []
try {
  const saved = JSON.parse(localStorage.getItem("history.v1") ?? "[]")
  if (Array.isArray(saved)) history = saved.slice(0, 50)
} catch {
  /* Corrupt or unavailable storage starts with an empty history. */
}

const records = new Map<number, Job>()
const failed = new Set<number>()
export const hasFailures = () => failed.size > 0
const finished = new Set<number>()
let order: number[] = []
let storageError = false
const notify = () => {
  version++
  for (const listener of listeners) listener()
}

function persist() {
  try {
    localStorage.setItem("history.v1", JSON.stringify(history))
    storageError = false
  } catch {
    storageError = true
  }
}
export const jobVersion = () => version
export const jobCount = () => outstanding
export const jobError = () => storageError
export const jobHistory = () => history
export const jobLength = () => order.length
export const jobAt = (index: number) =>
  records.get(order[order.length - 1 - index])!
export const isDraining = () => pending
export function clearJobs(past: boolean) {
  if (past) {
    history = []
    persist()
  } else {
    for (const id of finished) records.delete(id)
    finished.clear()
    failed.clear()
    order = order.filter((id) => records.has(id))
  }
  notify()
}

// One immutable snapshot per job, with a single notification per IPC page.
export function applyJobs(jobs: Job[], more: boolean) {
  pending = more
  const completed: Job[] = []
  let stamp = Math.max(Date.now(), (history[0]?.id ?? 0) + 1)
  for (const job of jobs) {
    const old = records.get(job.id)
    if (!old) order.push(job.id)
    if (old && active(old)) outstanding--
    records.set(job.id, job)
    if (active(job)) outstanding++
    else {
      finished.add(job.id)
      if (job.status !== "Completed") failed.add(job.id)
      completed.push({ ...job, id: stamp++ })
    }
  }
  if (completed.length) {
    history = [...completed.reverse(), ...history].slice(0, 50)
    persist()
  }
  if (finished.size > 16384) {
    for (const id of finished) {
      if (finished.size <= 15000) break
      records.delete(id)
      finished.delete(id)
      failed.delete(id)
    }
    order = order.filter((id) => records.has(id))
  }
  notify()
}

let draining = false
let requested = false
// Wake on an edge, then pull only while there is work, with one request in flight.
export async function drainJobs() {
  requested = true
  if (draining) return
  draining = true
  try {
    do {
      requested = false
      const page = await invoke<{ jobs: Job[]; more: boolean }>("read_jobs")
      applyJobs(page.jobs, page.more)
      if (page.more || requested)
        await new Promise((resolve) => setTimeout(resolve, 24))
    } while (pending || requested)
  } finally {
    draining = false
  }
}
