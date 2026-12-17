import { expect, test } from "vitest"
import {
  initial,
  updateCodec,
  change,
  dragCrop,
  cropCenter,
  savings,
} from "./recipe"
import { applyJobs, clearJobs, imageSummary } from "../jobs"
import type { Job } from "../model"

test("crop handles stay in bounds and retain a fixed ratio", () => {
  const bounds: [number, number] = [800, 400]
  const crop = cropCenter(bounds, 2)
  for (const side of ["nw", "n", "ne", "e", "se", "s", "sw", "w", "move"]) {
    const b = dragCrop(crop, side, 39, 72, bounds, 2)
    expect(b.width / b.height).toBeCloseTo(2, 1)
    expect(b.x + b.width).toBeLessThanOrEqual(800)
    expect(b.y + b.height).toBeLessThanOrEqual(400)
  }
})
test("format changes enforce metadata and alpha compatibility", () => {
  const edit = { ...initial("convert"), keepExif: true, keepProfile: true }
  expect(updateCodec(edit, "jpg").background).toEqual([255, 255, 255])
  expect(updateCodec(edit, "bmp").keepProfile).toBe(false)
  expect(updateCodec(edit, "ico").resize?.width).toBe(256)
  expect(updateCodec(edit, "webp", true).keepExif).toBe(true)
})
test("edits undo, redo, branch and bound history", () => {
  const empty = { past: [], present: initial("crop"), future: [] }
  let state = change(empty, { angle: 90 })
  const previous = change(state, "undo")
  expect(previous.present.angle).toBe(0)
  expect(change(previous, "redo").present.angle).toBe(90)
  expect(change(previous, { angle: 180 }).future).toHaveLength(0)
  for (let i = 0; i < 100; i++) state = change(state, { angle: i })
  expect(state.past).toHaveLength(50)
})
test("image progress and savings coalesce without counting partial outputs", () => {
  const job: Job = {
    source: "sample.png",
    id: 44,
    status: "Running",
    progress: 10,
    options: {
      operation: { tool: "image", edit: initial("compress") },
      directory: null,
      report: false,
      overwrite: false,
      suffix: "",
    },
  }
  applyJobs([job], true)
  applyJobs(
    [
      {
        ...job,
        status: "Completed",
        progress: 100,
        output: {
          value: "",
          path: "out.jpg",
          input_bytes: 120,
          output_bytes: 60,
        },
      },
      { ...job, id: 45, status: "Failed" },
    ],
    false,
  )
  expect(imageSummary()).toMatchObject({
    count: 2,
    progress: 200,
    completed: 1,
    failed: 1,
  })
  expect(savings(imageSummary().input, imageSummary().output)).toEqual({
    difference: 60,
    percent: 50,
  })
  clearJobs(false)
  expect(imageSummary().count).toBe(0)
})
