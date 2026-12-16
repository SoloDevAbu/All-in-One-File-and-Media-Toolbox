import { render, screen, fireEvent } from "@testing-library/react"
import { expect, test } from "vitest"
import App from "./App"

test("browser interaction confirms the setup and allows another check", () => {
  render(<App />)
  fireEvent.click(screen.getByRole("button", { name: "Run setup check" }))
  expect(screen.getByRole("status").textContent).toBe("Browser check passed")
  expect(screen.getByRole("button", { name: "Run again" })).toBeTruthy()
})
