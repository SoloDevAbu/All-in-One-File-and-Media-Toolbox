import { active, fileName, type Job } from "../model"
import { fromTool, portable, titles, type Plan } from "./plan"

export type Entry = {
  id: number
  batch: number
  source: string
  path?: string
  status: Job["status"]
  tool: string
  input: number
  output: number
  date: number
  duration: number
  search: string[]
  recipe?: Plan
}
export type Preset = {
  id: string
  name: string
  plan: Plan
  recent: number
  favorite: boolean
}
export const runs = new Map<number, Plan>()
export const remember = (id: number, p: Plan) => {
  runs.set(id, p)
  if (runs.size > 16384) runs.delete(runs.keys().next().value!)
}
const name = "toolbox.library"
let opening: Promise<IDBDatabase> | undefined
const request = <T>(req: IDBRequest<T>) =>
  new Promise<T>((resolve, reject) => {
    req.onsuccess = () => resolve(req.result)
    req.onerror = () => reject(req.error)
  })
const committed = (tx: IDBTransaction) =>
  new Promise<void>((resolve, reject) => {
    tx.oncomplete = () => resolve()
    tx.onabort = () => reject(tx.error ?? Error("Could not save local data"))
  })
export const retention = () => {
  const n = Number(localStorage.getItem("history.limit") ?? 100000)
  return [0, 1000, 10000, 100000].includes(n) ? n : 100000
}
const tokens = (text: string) =>
  [
    ...new Set(
      text
        .toLowerCase()
        .split(/[^\p{L}\p{N}]+/u)
        .filter(Boolean),
    ),
  ].slice(0, 24)
// Some queue snapshots deliberately omit selections, brush strokes, private
// fields and passwords. Never reconstruct a different recipe from those.
export function reusable(job: Job) {
  const saved = runs.get(job.batch ?? 0)
  if (saved) return saved
  switch (job.options.operation.tool) {
    case "vision":
    case "pdf":
    case "archive":
    case "metadata":
      return undefined
    default:
      return fromTool(job.options)
  }
}
function entry(j: Job, date: number, recipe = reusable(j)) {
  const input = j.output?.input_bytes ?? 0,
    output = j.output?.output_bytes ?? 0
  const tool = j.options.operation.tool
  const source = j.source
  const path = j.output?.path ?? undefined
  const batch = j.batch ?? date
  const label = recipe
    ? recipe.steps.map((s) => titles[s.kind]).join(" → ")
    : tool
  const search = tokens(
    [tool, label, fileName(source), fileName(path ?? "")].join(" "),
  )
  // No job result strings, errors, document content, credentials or private edits.
  return {
    slot: {
      date,
      source,
      path,
      status: j.status,
      batch,
      input,
      output,
      duration: j.duration ?? 0,
      tool: label,
      search,
    },
    recipe,
  }
}
async function open() {
  const req = indexedDB.open(name, 1)
  req.onupgradeneeded = () => {
    const db = req.result
    const store = db.createObjectStore("history", {
      keyPath: "id",
      autoIncrement: true,
    })
    store.createIndex("batch", "batch")
    store.createIndex("status", "status")
    store.createIndex("search", "search", { multiEntry: true })
    db.createObjectStore("plans")
    db.createObjectStore("presets", { keyPath: "id" })
    db.createObjectStore("meta")
  }
  const db = await request(req)
  db.onversionchange = () => {
    db.close()
    opening = undefined
  }
  const old = localStorage.getItem("history.v1")
  if (old) {
    const rows: Job[] = JSON.parse(old)
    if (!Array.isArray(rows))
      throw Error("Invalid legacy history. Original data retained.")
    const tx = db.transaction(["history", "plans", "meta"], "readwrite")
    const done = committed(tx)
    if (!(await request(tx.objectStore("meta").get("migrated")))) {
      for (const j of rows.slice(0, 50).reverse()) {
        if (
          !j?.options?.operation ||
          typeof j.source !== "string" ||
          !Number.isSafeInteger(j.id)
        )
          continue
        const { slot, recipe } = entry(j, j.id)
        tx.objectStore("history").add(slot)
        if (recipe) tx.objectStore("plans").put(recipe, slot.batch)
      }
      tx.objectStore("meta").put(true, "migrated")
    }
    await done
    localStorage.removeItem("history.v1")
  }
  return db
}
const database = () =>
  (opening ??= open().catch((e) => {
    opening = undefined
    throw e
  }))
function removePlan(tx: IDBTransaction, batch: number) {
  const remaining = tx.objectStore("history").index("batch").getKey(batch)
  remaining.onsuccess = () => {
    if (remaining.result === undefined) tx.objectStore("plans").delete(batch)
  }
}
export async function record(jobs: Job[]) {
  const limit = retention()
  if (!limit && !jobs.length) return
  const terminal = jobs.filter((j) => !active(j))
  if (!limit || (jobs.length && !terminal.length)) return
  const db = await database()
  // Ordinary submissions share a single immutable recipe. Resolve checksum
  // and information options only once per batch per page.
  const recipes = new Map<number, Plan>()
  const now = Date.now()
  const rows = terminal.map((job) => {
    if (!job.batch) return entry(job, now)
    const recipe = recipes.get(job.batch) ?? reusable(job)
    if (recipe) recipes.set(job.batch, recipe)
    return entry(job, now, recipe)
  })
  const tx = db.transaction(["history", "plans"], "readwrite")
  const done = committed(tx)
  const store = tx.objectStore("history")
  const written = new Set<number>()
  let last: IDBRequest<IDBValidKey> | undefined
  for (const { slot, recipe } of rows) {
    last = store.add(slot)
    if (recipe && !written.has(slot.batch)) {
      tx.objectStore("plans").put(recipe, slot.batch)
      written.add(slot.batch)
    }
  }
  // A normal page cannot exceed the limit while its largest generated ID
  // fits. Once above it (or on an explicit trim), handle gaps after deletes.
  function trim() {
    const count = store.count()
    count.onsuccess = () => {
      let excess = count.result - limit
      if (excess <= 0) return
      function evict() {
        const oldest = store.getAll(undefined, Math.min(256, excess))
        oldest.onsuccess = () => {
          const rows: Entry[] = oldest.result
          if (!rows.length) {
            tx.abort()
            return
          }
          const batches = new Set<number>()
          for (const row of rows) batches.add(row.batch)
          store.delete(IDBKeyRange.upperBound(rows[rows.length - 1].id))
          excess -= rows.length
          for (const batch of batches) removePlan(tx, batch)
          if (excess > 0) evict()
        }
      }
      evict()
    }
  }
  if (!last) trim()
  else
    last.onsuccess = () => {
      if (Number(last.result) > limit) trim()
    }
  await done
  window.dispatchEvent(new Event("history-written"))
}
export async function erase(row?: Entry) {
  const db = await database()
  const tx = db.transaction(["history", "plans"], "readwrite")
  if (row) {
    tx.objectStore("history").delete(row.id)
    removePlan(tx, row.batch)
  } else {
    tx.objectStore("history").clear()
    tx.objectStore("plans").clear()
  }
  await committed(tx)
}
export type Query = {
  q: string
  status: string
  batch?: number
  oldest: boolean
  after?: number
}
export async function readPage(
  { q, status, batch, oldest, after }: Query,
  signal?: AbortSignal,
) {
  const db = await database()
  const words = tokens(q)
  const tx = db.transaction(["history", "plans"])
  const store = tx.objectStore("history")
  const rows: Entry[] = []
  // Exact token index lookup for search. Use increasing or decreasing primary
  // keys for all other views so advancing pages never loads skipped values.
  const match = words[0]
  const index = batch ? "batch" : match ? "search" : status ? "status" : ""
  const key = batch || match || status
  const range = index
    ? IDBKeyRange.only(key)
    : after
      ? oldest
        ? IDBKeyRange.lowerBound(after, true)
        : IDBKeyRange.upperBound(after, true)
      : undefined
  const cursor = (index ? store.index(index) : store).openCursor(
    range,
    oldest ? "next" : "prev",
  )
  const recipes = new Map<number, IDBRequest<Plan>>()
  const done = committed(tx)
  cursor.onsuccess = () => {
    const c = cursor.result
    if (!c || signal?.aborted) return
    if (
      index &&
      after &&
      (oldest ? Number(c.primaryKey) < after : Number(c.primaryKey) > after)
    ) {
      c.continuePrimaryKey(key, after)
      return
    }
    const row = c.value as Entry
    if (
      row.id !== after &&
      (!status || row.status === status) &&
      words.every((w) => row.search.includes(w))
    ) {
      rows.push(row)
      if (!recipes.has(row.batch))
        recipes.set(row.batch, tx.objectStore("plans").get(row.batch))
    }
    if (rows.length < 51) c.continue()
  }
  await done
  for (const row of rows) row.recipe = recipes.get(row.batch)?.result
  return { rows: rows.slice(0, 50), more: rows.length > 50 }
}
export async function presets(): Promise<Preset[]> {
  const db = await database()
  return request(db.transaction("presets").objectStore("presets").getAll())
}
export async function save(p: Preset, remove = false) {
  const db = await database()
  if (!remove) portable(p.plan, p.name)
  const tx = db.transaction("presets", "readwrite")
  const store = tx.objectStore("presets")
  const done = committed(tx)
  if (remove) store.delete(p.id)
  else {
    const count = store.count()
    count.onsuccess = () => {
      if (count.result < 500) store.put(p)
      else {
        const existing = store.get(p.id)
        existing.onsuccess = () => {
          if (existing.result) store.put(p)
          else tx.abort()
        }
      }
    }
  }
  await done
  window.dispatchEvent(new Event("presets-changed"))
}
export function favorite(name: string, plan: Plan): Preset {
  return {
    id: crypto.randomUUID(),
    name,
    plan,
    favorite: true,
    recent: Date.now(),
  }
}

export { fromTool } from "./plan"
