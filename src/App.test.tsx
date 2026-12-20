import { fireEvent, render, screen, cleanup } from "@testing-library/react"
import { afterEach, expect, test } from "vitest"
import App, { mergeFiles } from "./App"
import { browserFiles, validSettings, defaults, size } from "./model"

afterEach(() => {
  cleanup()
  localStorage.clear()
})
test("filtering and navigating the tool catalog", async () => {
  render(<App />)
  fireEvent.change(screen.getByLabelText("Search all tools"), {
    target: { value: "sha-256" },
  })
  expect(screen.queryByText("Image Converter")).toBeNull()
  fireEvent.click(screen.getByText("Checksum Generator"))
  expect((await screen.findByRole("combobox")).textContent).toContain("MD5")
})
test("invalid preferences cannot re-enable overwrite", () => {
  expect(validSettings({ ...defaults, suffix: "../" })).toBe(false)
  expect(validSettings({ ...defaults, limit: 0 })).toBe(false)
  expect(defaults.overwrite).toBe(false)
})
test("duplicate selections collapse and limits apply", () => {
  const input = new File(["123"], "input.txt")
  const { files } = browserFiles([input, input])
  expect(mergeFiles([], files)).toHaveLength(1)
  expect(browserFiles(Array(16385).fill(input)).errors.length).toBe(1)
  expect(size(1024)).toBe("1.0 KiB")
})
test("settings survive a remount", () => {
  const view = render(<App />)
  expect(localStorage.getItem("settings.v1")).toBeNull()
  fireEvent.click(screen.getByText("Settings"))
  fireEvent.click(screen.getByText("Dark"))
  view.unmount()
  render(<App />)
  expect(document.querySelector(".theme-Dark")).toBeTruthy()
})
