import { expect, test } from "vitest"
import { options, choose, kind, type Result } from "./plan"
test("extraction offers only supported formats with available content", () => {
  const data = {
    formats: ["pdf", "docx", "txt", "images", "tables"],
    preview: { images: 2, tables: 0 },
  } as Result
  expect(options("extractText", data)).toEqual(["txt", "images"])
  expect(options("documentConvert", data)).toEqual([
    "pdf",
    "docx",
    "txt",
    "images",
  ])
  expect(kind("Notes.अ.DOCX")).toBe("docx")
})
test("export worksheets in source order and keep at least one selected", () => {
  expect(choose([], 1, 3)).toEqual([0, 2])
  expect(choose([0, 2], 1, 3)).toEqual([0, 1, 2])
  expect(choose([2], 2, 3)).toEqual([2])
})
