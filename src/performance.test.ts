import { expect, test, vi } from "vitest"
import { invoke } from "@tauri-apps/api/core"
import {
  applyJobs,
  clearJobs,
  jobLength,
  jobCount,
  jobAt,
  jobHistory,
  subscribe,
} from "./jobs"
import { watchIdle } from "./memory"
import { clearPreviews, preview, releasePreview } from "./previews"
import type { Info, Job } from "./model"

vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn(),
  isTauri: () => true,
}))

test("job pages notify once and evict old terminal records without losing active jobs", () => {
  const signal = vi.fn()
  const stop = subscribe(signal)
  const job: Job = {
    id: 1,
    status: "Running",
    source: "a",
    progress: 1,
    options: {
      operation: { tool: "info" },
      directory: null,
      suffix: "",
      overwrite: false,
      report: false,
    },
  }
  applyJobs([job], true)
  for (let page = 0; page < 65; page++) {
    applyJobs(
      Array.from({ length: 256 }, (_, i) => ({
        ...job,
        id: 2 + 256 * page + i,
        status: "Completed",
      })),
      page < 64,
    )
  }
  expect(signal).toHaveBeenCalledTimes(66)
  expect(jobCount()).toBe(1)
  expect(jobLength()).toBeLessThanOrEqual(16385)
  expect(jobAt(0).id).toBe(16641)
  expect(jobHistory()).toHaveLength(50)
  expect(jobHistory()[0].id - jobHistory()[49].id).toBe(49)
  clearJobs(false)
  expect(jobAt(0)).toBe(job)
  applyJobs([{ ...job, status: "Completed" }], false)
  expect(jobCount()).toBe(0)
  stop()
  clearJobs(false)
  clearJobs(true)
})

test("preview generation serializes decodes and drops unmounted and evicted entries", async () => {
  const file = (path: string): Info => ({
    path,
    name: path,
    format: "png",
    size: 100,
    modified: null,
    image: true,
  })
  const first = file("first")
  let finish!: (url: string) => void
  vi.mocked(invoke)
    .mockReturnValueOnce(
      new Promise<string>((resolve) => {
        finish = resolve
      }),
    )
    .mockResolvedValue("x")
  const skipped = vi.fn()
  const initial = new Promise<string>((resolve) => preview(first, resolve))
  const cancel = preview(file("skip"), skipped)
  cancel?.()
  expect(invoke).toHaveBeenCalledTimes(1)
  finish("url")
  expect(await initial).toBe("url")
  expect(skipped).not.toHaveBeenCalled()
  const get = (info: Info) =>
    new Promise<string>((resolve) => preview(info, resolve))
  expect(await get(first)).toBe("url")
  for (let i = 0; i < 128; i++) await get(file(String(i)))
  expect(await get(first)).toBe("x")
  expect(invoke).toHaveBeenCalledTimes(130)
  releasePreview(first.path)
  await get(first)
  expect(invoke).toHaveBeenCalledTimes(131)
  vi.spyOn(document, "hidden", "get").mockReturnValue(true)
  document.dispatchEvent(new Event("visibilitychange"))
  const queued = get(first)
  expect(invoke).toHaveBeenCalledTimes(131)
  vi.restoreAllMocks()
  document.dispatchEvent(new Event("visibilitychange"))
  await queued
  expect(invoke).toHaveBeenCalledTimes(132)
  clearPreviews()
})

test("idle memory hint is one-shot and defers to playback and queued work", () => {
  vi.useFakeTimers()
  const hint = vi.fn()
  const player = document.createElement("video")
  document.body.append(player)
  const stop = watchIdle(hint)
  try {
    vi.advanceTimersByTime(1999)
    expect(hint).not.toHaveBeenCalled()
    vi.advanceTimersByTime(1)
    expect(hint.mock.calls).toEqual([[true]])
    vi.advanceTimersByTime(60000)
    expect(hint).toHaveBeenCalledTimes(1)
    let playing = true
    Object.defineProperty(player, "paused", { get: () => !playing })
    player.dispatchEvent(new Event("play"))
    vi.advanceTimersByTime(60000)
    expect(hint.mock.calls).toEqual([[true], [false]])
    playing = false
    player.dispatchEvent(new Event("pause"))
    const job: Job = {
      id: 42,
      source: "input",
      status: "Running",
      progress: 10,
      options: {
        operation: { tool: "info" },
        directory: null,
        suffix: "",
        overwrite: false,
        report: false,
      },
    }
    applyJobs([job], false)
    vi.advanceTimersByTime(60000)
    expect(hint).toHaveBeenCalledTimes(2)
    applyJobs([{ ...job, status: "Completed" }], false)
    vi.advanceTimersByTime(5000)
    expect(hint).toHaveBeenLastCalledWith(true)
    window.dispatchEvent(new Event("keydown"))
    expect(hint).toHaveBeenLastCalledWith(false)
  } finally {
    stop()
    player.remove()
    clearJobs(false)
    clearJobs(true)
    vi.useRealTimers()
  }
})

test("inactive thumbnail cache retains recent entries and releases older ones", async () => {
  vi.useFakeTimers()
  try {
    const read = (info: Info) =>
      new Promise((resolve) => preview(info, resolve))
    const files = Array.from({ length: 20 }, (_, i) => ({
      path: String(i),
      name: String(i),
      format: "png",
      size: 100,
      modified: null,
      image: true,
    }))
    vi.mocked(invoke).mockResolvedValue("initial")
    for (const file of files) await read(file)
    vi.mocked(invoke).mockResolvedValue("regenerated")
    vi.advanceTimersByTime(59000)
    expect(await read(files[0])).toBe("initial")
    vi.advanceTimersByTime(60000)
    expect(await read(files[0])).toBe("initial")
    expect(await read(files[1])).toBe("regenerated")
  } finally {
    clearPreviews()
    vi.useRealTimers()
  }
})

test("queue keeps at most one history write in flight and recovers after a failed write", async () => {
  const { drainJobs, jobError } = await import("./jobs")
  const store = await import("./batch/store")
  let release!: () => void
  const write = vi
    .spyOn(store, "record")
    .mockReturnValueOnce(
      new Promise<void>((resolve) => {
        release = resolve
      }),
    )
    .mockRejectedValueOnce(Error("quota exceeded"))
    .mockResolvedValue(undefined)
  const job = {
    status: "Completed",
    source: "x",
    options: { operation: { tool: "info" } },
  }
  const read = vi.mocked(invoke).mockClear()
  for (const id of [1, 2, 3])
    read.mockResolvedValueOnce({ jobs: [{ ...job, id }], more: id === 1 })
  try {
    const pending = drainJobs()
    await vi.waitFor(() => expect(write).toHaveBeenCalledTimes(1))
    await drainJobs()
    expect(read).toHaveBeenCalledTimes(1)
    release()
    await pending
    expect(jobError()).toBe(true)
    expect(jobLength()).toBe(2)
    await drainJobs()
    expect(jobError()).toBe(false)
    expect(jobLength()).toBe(3)
  } finally {
    release()
    write.mockRestore()
    clearJobs(false)
    clearJobs(true)
  }
})
