import { test, expect } from "@playwright/test"

test("desktop defaults require opt-in and can be restored offline", async ({
  page,
}) => {
  await page.goto("/")
  await expect(page.locator("html")).toHaveAttribute(
    "data-offline-ready",
    "true",
  )
  await page.context().setOffline(true)
  await page.getByTitle("Settings").click()
  const box = page.getByRole("region", { name: "Desktop integration" })
  await expect(box.getByLabel("Show Drop Zone")).not.toBeChecked()
  await expect(box.getByLabel("Launch at login")).toBeDisabled()
  await expect(
    box.getByLabel("Close to tray", { exact: false }),
  ).not.toBeChecked()
  await box.getByText("Default actions by file type").click()
  const auto = box.getByLabel(/Automatically process/)
  await expect(auto).not.toBeChecked()
  const image = box
    .locator("details")
    .filter({ hasText: "Default actions by file type" })
    .getByRole("combobox")
    .first()
  await image.selectOption("compress")
  await expect(auto).not.toBeChecked()
  await auto.check()
  const save = box.getByText("Apply desktop settings")
  await save.click()
  await expect(box.getByRole("status")).toContainText("Saved")
  await page.getByTitle("Dashboard").click()
  await page.getByTitle("Settings").click()
  await box.getByText("Default actions by file type").click()
  await expect(auto).toBeChecked()
  await expect(image).toHaveValue("compress")
  await box.getByText("Restore defaults").click()
  await save.click()
  await expect(auto).not.toBeChecked()
  await expect(image).toHaveValue("")
})
