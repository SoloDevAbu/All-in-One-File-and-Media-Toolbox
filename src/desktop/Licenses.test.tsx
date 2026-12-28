import { render, screen, fireEvent, cleanup } from "@testing-library/react"
import { expect, test, vi } from "vitest"
import { invoke } from "@tauri-apps/api/core"
import Licenses from "./Licenses"

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }))
test("notices load on demand as plain text and close releases the reader", async () => {
  vi.mocked(invoke).mockResolvedValueOnce(["license.txt"]).mockResolvedValueOnce("<b>terms</b>")
  render(<Licenses />)
  expect(invoke).not.toHaveBeenCalled()
  const button = screen.getByRole("button", { name: "Third-party licenses" })
  fireEvent.click(button)
  await screen.findByText("license.txt")
  fireEvent.change(screen.getByRole("combobox"), { target: { value: "license.txt" } })
  await screen.findByText("<b>terms</b>")
  fireEvent.click(button)
  expect(screen.queryByText("<b>terms</b>")).toBeNull()
  cleanup()
})
