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
import { clearPreviews, preview } from "./previews"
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
  clearPreviews()
})
