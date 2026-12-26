import { test, expect, vi } from "vitest"
import { invoke } from "@tauri-apps/api/core"
import { make, plan } from "../batch/plan"
import { presets, save } from "../batch/store"
import { applyJobs } from "../jobs"
import type { Job } from "../model"
import { dispatch, start, type Snapshot } from "./controller"

vi.mock("@tauri-apps/api/core", () => ({
  isTauri: () => true,
  invoke: vi.fn(async () => undefined),
}))
vi.mock("../batch/store", () => ({
  presets: vi.fn(),
  remember: vi.fn(),
  save: vi.fn(),
}))

test("the main reader submits a saved workflow once and forwards only matching progress", async () => {
  const favorite = {
    id: "sample",
    name: "Shop",
    favorite: true,
    recent: 0,
    plan: plan(make("cutout"), make("image")),
  }
  vi.mocked(presets).mockResolvedValue([favorite])
  const fail = vi.fn()
  await start(vi.fn(), fail, "Dark")
  const requests = (kind: string) =>
    vi
      .mocked(invoke)
      .mock.calls.filter(([command]) => command === "desktop")
      .map(
        ([, args]) =>
          (
            args as {
              request: { kind: string; batch: number; snapshot: Snapshot }
            }
          ).request,
      )
      .filter((x) => x.kind === kind)
  const last = () => requests("update").at(-1)!.snapshot
  dispatch({ key: "favorite:sample" })
  dispatch({ key: "reading", id: 42 })
  dispatch({
    key: "drop",
    id: 42,
    name: "item.png",
    count: 1,
    size: 123,
    kinds: [["png", "PNG"]],
    automatic: true,
  })
  expect(last().list?.[0].id).toBe("preset:sample")
  expect(requests("start")).toHaveLength(0)
  dispatch({ key: "run:41:preset:sample" })
  dispatch({ key: "run:42:preset:sample" })
  dispatch({ key: "run:42:preset:sample" })
  expect(requests("start")).toHaveLength(1)
  expect(requests("start")[0]).toMatchObject({ id: 42, plan: favorite.plan })
  const batch = requests("start")[0].batch
  const job: Job = {
    id: 1,
    batch,
    source: "/private/item.png",
    status: "Running",
    progress: 32,
    options: {
      operation: {
        tool: "workflow",
        ticket: { index: 0, steps: 2, group: "test" },
      },
      directory: null,
      suffix: "",
      overwrite: false,
      report: false,
    },
  }
  applyJobs([job, { ...job, id: 2, batch: 7, status: "Completed" }], false)
  dispatch({ key: "ready" })
  expect(last().progress).toBe(32)
  expect(JSON.stringify(last())).not.toContain("/private")
  dispatch({ key: "cancel" })
  expect(requests("cancel")).toEqual([{ kind: "cancel", batch }])
  applyJobs([{ ...job, status: "Cancelled" }], false)
  dispatch({ key: "ready" })
  expect(last().status).toContain("Cancelled")
  expect(last().running).toBe(false)
  await vi.waitFor(() => expect(save).toHaveBeenCalledOnce())
  expect(fail).not.toHaveBeenCalled()
  dispatch({ key: "hide" })
})
