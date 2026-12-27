import { render, screen, fireEvent, cleanup } from "@testing-library/react"
import { expect, test, vi } from "vitest"
import { invoke } from "@tauri-apps/api/core"
import Updates, { check } from "./Updates"

vi.mock("@tauri-apps/api/core", () => ({
  isTauri: () => true,
  Channel: class {},
  invoke: vi.fn(),
}))
test("checks are opt-in and prompts never store the access pass", async () => {
  const request = vi.mocked(invoke)
  await check(true)
  expect(request).not.toHaveBeenCalled()
  request
    .mockResolvedValueOnce({ current: "0.2.0", host: "store.example" })
    .mockResolvedValueOnce({ version: "1.0.0", notes: "Fixes", bytes: 4096 })
    .mockRejectedValueOnce("Access denied")
  render(<Updates />)
  fireEvent.click(await screen.findByText("Check for updates"))
  await screen.findByText("Fixes")
  fireEvent.click(screen.getByRole("checkbox"))
  vi.spyOn(window, "confirm").mockReturnValue(true)
  const pass = screen.getByLabelText(/One-time update pass/) as HTMLInputElement
  fireEvent.change(pass, { target: { value: "private-value" } })
  fireEvent.click(screen.getByText("Install and restart"))
  expect((await screen.findByRole("alert")).textContent).toBe("Access denied")
  expect(pass.value).toBe("")
  expect(JSON.stringify(localStorage)).not.toContain("private-value")
  fireEvent.click(screen.getByText("Remind me later"))
  await check(true)
  expect(request).toHaveBeenCalledTimes(3)
  cleanup()
  localStorage.clear()
  vi.restoreAllMocks()
})
