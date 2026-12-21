import { test, expect } from "vitest"
import { box, defaults, paint, type Stroke } from "./plan"
test("regions work in either direction and stay normalized", () => {
  expect(box([1, 0.75], [0, 0.25])).toEqual([0, 0.25, 1, 0.5])
})
test("a new brush stroke replaces redo without mutating a submitted mask", () => {
  const s: Stroke = { restore: false, radius: 0.03, points: [[0.5, 0.5]] }
  const first = paint({ done: [], next: [] }, s)
  const back = paint(first, "undo")
  expect(paint(back, "redo")).toEqual(first)
  expect(paint(back, { ...s, restore: true }).next).toHaveLength(0)
  expect(first.done).toEqual([s])
  expect(paint(first, "reset").done).toHaveLength(0)
})
test("independent workspaces default to bundled offline models", () => {
  expect(defaults(true).model).toBe("fast")
  expect(defaults(false)).toMatchObject({
    background: "transparent",
    model: "compact",
    format: "png",
  })
})
