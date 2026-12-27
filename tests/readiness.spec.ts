import { test, expect } from "@playwright/test"
import { tools } from "../src/catalog"

test("every catalog entry opens offline in a compact window", async ({
  page,
}, info) => {
  test.setTimeout(120000)
  const errors: string[] = []
  page.on("pageerror", (e) => errors.push(e.message))
  page.on("request", (r) => {
    if (/^https?:/.test(r.url()) && new URL(r.url()).hostname !== "127.0.0.1")
      errors.push(r.url())
  })
  await page.setViewportSize({ width: 720, height: 540 })
  await page.goto("/")
  await expect(page.locator("html")).toHaveAttribute(
    "data-offline-ready",
    "true",
  )
  await page.context().setOffline(true)
  await page.emulateMedia({ reducedMotion: "reduce", colorScheme: "dark" })
  const search = page.getByLabel("Search all tools")
  const capture = async (id: string) =>
    page.screenshot({
      path: process.env.REVIEW_SHOTS
        ? process.env.REVIEW_SHOTS + "/" + id + ".png"
        : info.outputPath(id + ".png"),
    })
  await capture("dashboard")
  await search.fill("unknown tool")
  await capture("search")
  const overflow: string[] = []
  expect(new Set(tools.map((t) => t.id)).size).toBe(tools.length)
  for (const t of tools) {
    await search.fill(t.title)
    await page
      .locator(".card h3")
      .filter({ hasText: new RegExp("^" + t.title + "$") })
      .click({ timeout: 4000 })
    await expect(page.locator("h1:visible")).toHaveText(t.title, {
      timeout: 2500,
    })
    if (process.env.REVIEW_SHOTS) await capture(t.id)
    const width = await page
      .locator("main")
      .first()
      .evaluate((m) => m.scrollWidth - m.clientWidth)
    if (width > 2) overflow.push(t.id + ":" + width)
  }
  expect(overflow).toEqual([])
  await page.getByTitle("Settings").click()
  await page.locator(".deskSettings").scrollIntoViewIfNeeded()
  await capture("settings")
  expect(errors).toEqual([])
})

test("global search and Escape preserve workspace edits", async ({ page }) => {
  await page.goto("/")
  const search = page.getByLabel("Search all tools")
  await search.fill("webp")
  await page.getByText("Image Converter").click()
  const format = page.getByLabel("Output format")
  await format.selectOption("webp")
  await page.keyboard.press("Control+k")
  await expect(search).toBeFocused()
  await search.fill("no-such-tool")
  await expect(format).toBeHidden()
  await search.press("Escape")
  await expect(format).toBeVisible()
  await expect(format).toHaveValue("webp")
})
