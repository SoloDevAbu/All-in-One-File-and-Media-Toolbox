import { expect, test } from "vitest"
import {
  blank,
  change,
  defaults,
  generate,
  initial,
  move,
  revise,
  selectedRange,
  type Details,
} from "./plan"
import { tools } from "../catalog"
test("all fifteen PDF operations are discoverable", () => {
  expect(
    tools
      .filter((t) => t.category === 3)
      .map((t) => t.id.slice(3).toLowerCase())
      .sort(),
  ).toEqual(
    [
      "organize",
      "merge",
      "split",
      "extract",
      "compress",
      "raster",
      "images",
      "text",
      "embedded",
      "info",
      "stamp",
      "crop",
      "protect",
      "unlock",
      "metadata",
    ].sort(),
  )
})
test("large page plans preserve source references and order", () => {
  const plan = generate([{ pages: 9970 }, { pages: 30 }] as Details[])
  const selection = new Set([9999, 0])
  expect(selectedRange(selection)).toBe("1,10000")
  const edited = move(revise(plan, selection, "Rotate"), 9999, 0)
  expect(edited[0]).toEqual({ file: 1, page: 30, turn: 90 })
  expect(edited[1].turn).toBe(90)
  expect(plan[9999].turn).toBe(0)
  expect(revise(edited, selection, "Delete")).toHaveLength(9998)
  expect(revise(edited, selection, "Reverse")[0]).toEqual(edited[9999])
  expect(revise([blank()], new Set([0]), "Duplicate")).toHaveLength(2)
})
test("undo is bounded and cannot cross different document sets", () => {
  let h = initial(defaults("organize"))
  for (let i = 1; i <= 40; i++) h = change(h, { margin: i })
  expect(h.past).toHaveLength(20)
  expect(change(h, "undo").current.margin).toBe(39)
  expect(change(change(h, "undo"), "redo").current.margin).toBe(40)
  expect(change(h, "reset").current).toEqual(defaults("organize"))
  expect(change(h, { load: defaults("organize") }).past).toEqual([])
})
