import { test, expect } from "vitest"
import {
  builtins,
  parsePreset,
  plan,
  make,
  portable,
  preflight,
  fromTool,
  validate,
} from "./plan"
test("all built-ins round trip and preserve compatible types", () => {
  for (const [name, p] of Object.entries(builtins)) {
    expect(parsePreset(JSON.stringify(portable(p, name)))).toEqual({
      name,
      plan: p,
    })
  }
  expect(
    preflight(builtins["Web-optimized images"], ["png", "avif"])[1].detail,
  ).toContain("Combined")
  expect(
    preflight(builtins["Convert and merge documents"], ["docx"]).every(
      (s) => !s.message,
    ),
  ).toBe(true)
  expect(
    preflight(plan(make("pdf"), make("image")), ["pdf"])[1].message,
  ).toContain("Incompatible")
})
test("refuse executable steps, path grants, unexpected keys and malformed settings", () => {
  const p = plan(make("info"))
  const invalid = [
    { ...p, version: 2 },
    { ...p, pattern: "../folder" },
    { ...p, steps: [{ kind: "shell" }] },
    { ...p, steps: [{ kind: "info", password: "x" }] },
    { ...p, steps: [{ kind: "image", edit: {} }] },
    { ...p, steps: Array(13).fill(make("info")) },
  ]
  for (const value of invalid)
    expect(() =>
      parsePreset(JSON.stringify({ name: "sample", plan: value })),
    ).toThrow()
  const media = make("media")
  if (media.kind !== "media") throw Error()
  for (const edit of [
    { text: "private" },
    { extra: ["file.mp4"] },
    { logo: "secret.png" },
    { quality: -2 },
    { pattern: "../x" },
  ]) {
    expect(() =>
      validate(plan({ ...media, edit: { ...media.edit, ...edit } })),
    ).toThrow()
  }
})
test("settings from tools never save input grants or text", () => {
  const s = make("media")
  if (s.kind !== "media") throw Error()
  const safe = fromTool({
    operation: {
      tool: "media",
      edit: { ...s.edit, text: "private", extra: ["secret.mp4"] },
    },
    directory: "/secret",
    overwrite: false,
    suffix: "-copy",
    report: false,
  })
  expect(safe).toBeDefined()
  expect(JSON.stringify(safe)).not.toMatch(/private|secret/)
})

test("protected archives cannot silently become unencrypted presets", () => {
  const archive = (password: string) =>
    fromTool({
      operation: {
        tool: "archive",
        edit: {
          action: "create",
          format: "zip",
          level: 6,
          max_mib: 512,
          max_entries: 1000,
          password,
          selected: [],
        },
      },
      directory: null,
      suffix: "",
      report: false,
      overwrite: false,
    })
  expect(archive("")).toBeDefined()
  expect(archive("private")).toBeUndefined()
})
