import { test, expect } from "vitest"
import {
  actions,
  automatic,
  choices,
  classify,
  initial,
  type Drop,
} from "./actions"
import { validate, make, plan } from "../batch/plan"
const d: Drop = {
  id: 1,
  name: "one.png",
  kinds: [["png", "PNG"]],
  count: 1,
  size: 345,
  automatic: true,
}
test("all desktop recipes pass the portable validator", () => {
  for (const a of actions) validate(a.recipe)
})
test("detected conflicts, mixed sets, and grouped operations", () => {
  expect(classify({ ...d, kinds: [["jpg", "PDF"]] })).toBe("Other")
  expect(
    classify({ ...d, kinds: [...d.kinds, ["mp3", "MP3 (extension)"]] }),
  ).toBe("Mixed")
  const pdf = { ...d, kinds: [["pdf", "PDF"]] as Drop["kinds"] }
  const has = (count: number) =>
    choices({ ...pdf, count }, [], []).some((x) => x.id === "merge")
  expect(has(1)).toBe(false)
  expect(has(2)).toBe(true)
})
test("auto runs require an explicitly configured drop and never invoke saved or incompatible actions", () => {
  const settings = { ...initial, defaults: { Image: "compress" } }
  expect(automatic(settings, d)).toBeUndefined()
  const on = { ...settings, automatic: true }
  expect(automatic(on, d)?.id).toBe("compress")
  expect(automatic(on, { ...d, automatic: false })).toBeUndefined()
  for (const id of ["preset:secret", "rename", "unpack", "mp4"])
    expect(automatic({ ...on, defaults: { Image: id } }, d)).toBeUndefined()
  const recipe = plan(make("cutout"), make("image"))
  expect(
    choices(
      d,
      [{ id: "a", name: "Product", favorite: true, recent: 1, plan: recipe }],
      [],
    )[0].id,
  ).toBe("preset:a")
})
