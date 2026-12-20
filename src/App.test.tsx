import { fireEvent, render, screen, cleanup } from "@testing-library/react"
import { afterAll, afterEach, expect, test, vi } from "vitest"
import App, { mergeFiles } from "./App"
import { browserFiles, validSettings, defaults, size } from "./model"

// Browser-mode App preloads lazy workspaces for offline use. Let Vite finish
// their CSS imports before jsdom is torn down, including on busy builders.
afterAll(() => vi.dynamicImportSettled())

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
test("file workspaces share selections and require native processing", async () => {
  render(<App />)
  fireEvent.click(screen.getByText("Archive Manager"))
  const format = await screen.findByLabelText("Archive format")
  fireEvent.change(format, { target: { value: "tar.gz" } })
  expect(screen.queryByLabelText(/password/i)).toBeNull()
  fireEvent.click(screen.getByRole("button", { name: "Test" }))
  expect(
    (
      screen.getByRole("button", {
        name: "Test integrity",
      }) as HTMLButtonElement
    ).disabled,
  ).toBe(true)
  fireEvent.change(screen.getByLabelText("Search all tools"), {
    target: { value: "Bulk File Renamer" },
  })
  fireEvent.click(screen.getByText("Bulk File Renamer"))
  fireEvent.click(await screen.findByText("Add rule"))
  expect((screen.getByLabelText("Rule 2") as HTMLSelectElement).value).toBe(
    "prefix",
  )
})
