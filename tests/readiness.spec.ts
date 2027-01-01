import { test, expect } from "@playwright/test"
import { categories, tools } from "../src/catalog"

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
    // The heading mounts before the lazy workspace. Audit the actual controls.
    await expect(page.locator("main .loading")).toHaveCount(0)
    await expect(page.locator("main button:visible").nth(1)).toBeVisible()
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

test("catalog navigation, favorites and layout work offline with the keyboard", async ({
  page,
}) => {
  await page.setViewportSize({ width: 1200, height: 820 })
  await page.goto("/")
  await expect(page.locator("html")).toHaveAttribute(
    "data-offline-ready",
    "true",
  )
  await page.context().setOffline(true)
  for (const [i, category] of categories.entries()) {
    const tab = page.getByTitle(category.name, { exact: true })
    await expect(tab).toBeInViewport()
    await tab.click()
    await expect(page.locator(".cards .card")).toHaveCount(
      tools.filter((t) => t.category === i).length,
    )
  }
  const tool = page.locator('[data-tool="workflow"]')
  const star = page.getByRole("button", {
    name: "Favorite Workflow Builder",
    exact: true,
  })
  await star.focus()
  await page.keyboard.press("Space")
  await expect(star).toHaveAttribute("aria-pressed", "true")
  await tool.press("Enter")
  await expect(page.locator("main h1")).toBeFocused()
  await expect(page.getByTitle("Automation", { exact: true })).toHaveAttribute(
    "aria-current",
    "location",
  )
  await page.getByTitle("Back to Automation").click()
  await expect(tool).toBeFocused()
  await page.getByTitle("Dashboard").click()
  await page.getByTitle("List view").click()
  await expect(page.locator(".asList .card")).toHaveCount(tools.length)
  await page.getByRole("button", { name: "Favorites", exact: true }).click()
  await expect(page.locator(".card")).toHaveCount(1)
  await tool.click()
  await page.getByTitle("Back to dashboard").click()
  await expect(page.locator(".asList .card")).toHaveCount(1)
  await star.press("Space")
  await expect(
    page.getByRole("button", { name: "Favorites", exact: true }),
  ).toBeFocused()
  await page.getByText("Show all tools").click()
  await page.getByTitle("Grid view").click()
  await tool.click()
  await page.getByTitle("Back to dashboard").click()
  await expect(tool).toBeFocused()
  await expect(tool).toBeInViewport({ ratio: 0.9 })
})

test("search restores the correct result, editor focus and draft", async ({
  page,
}) => {
  await page.goto("/")
  const search = page.getByLabel("Search all tools")
  await search.fill("converter webp")
  await search.press("ArrowDown")
  const first = page.locator('[data-tool="convert"]')
  await expect(first).toBeFocused()
  await page.keyboard.press("Enter")
  const format = page.getByLabel("Output format")
  await format.selectOption("webp")
  await format.press("Control+k")
  await search.fill("Video Converter")
  await search.press("Control+Enter")
  await expect(page.locator("main .searchResults")).toBeVisible()
  await search.fill("unmatched search")
  await search.press("Escape")
  await expect(format).toBeFocused()
  await expect(format).toHaveValue("webp")
  await page.getByTitle("Back to search results").click()
  await expect(search).toHaveValue("converter webp")
  await expect(first).toBeFocused()
  await search.fill("Video Converter")
  await search.press("Enter")
  const tabs = page.locator(".inspectorTabs")
  await expect(tabs.getByText("Format")).toBeVisible()
  // A shrinking navigation flex item used to clip these labels.
  expect(
    await tabs.evaluate((el) => el.scrollHeight - el.clientHeight),
  ).toBeLessThanOrEqual(1)
  for (const tab of await tabs.getByRole("button").all()) {
    await tab.click()
    await expect(tab).toHaveAttribute("aria-pressed", "true")
  }
  await expect(page.locator(".mediaStudio .drop")).toHaveClass(/compact/)
  await page.getByText("Add folder").click({ trial: true })
})

test("compact utilities and empty states stay actionable with the sidebar expanded", async ({
  page,
}) => {
  await page.setViewportSize({ width: 720, height: 540 })
  await page.emulateMedia({ colorScheme: "dark", reducedMotion: "reduce" })
  await page.goto("/")
  await page.getByTitle("Expand sidebar").click()
  const menu = page.getByLabel("Filter categories")
  await menu.fill("xyz")
  await expect(page.getByText("No matching categories")).toBeVisible()
  await menu.press("Escape")
  await page.getByTitle("Processing Queue").click()
  await page.getByText("Browse tools").click()
  await page.getByTitle("Processing History").click()
  await page.getByLabel("Search history").fill("missing")
  await page.getByText("Clear filters").click()
  await expect(page.getByText("No processing history yet.")).toBeVisible()
  await page.getByTitle("Settings").click()
  await page.getByText("Global shortcuts").click()
  for (const target of ["header", "main", ".settings", ".deskSettings"]) {
    expect(
      await page
        .locator(target)
        .first()
        .evaluate((e) => e.scrollWidth - e.clientWidth),
    ).toBeLessThanOrEqual(2)
  }
})

test("long media names keep ordering and mixed selection controls reachable", async ({
  page,
}) => {
  await page.setViewportSize({ width: 720, height: 540 })
  await page.goto("/")
  await page.getByTitle("Expand sidebar").click()
  await page.getByLabel("Search all tools").fill("Video Merger")
  await page.getByText("Video Merger", { exact: true }).click()
  await page
    .locator("input[type=file]")
    .first()
    .setInputFiles(
      [1, 2].map((i) => ({
        name: "clip" + i + "-a-long-title".repeat(12) + ".mp4",
        mimeType: "video/mp4",
        buffer: Buffer.from("layout fixture"),
      })),
    )
  const join = page.locator(".join")
  await expect(join.getByText("Move up")).toHaveCount(2)
  expect(
    await join.evaluate((el) => el.scrollWidth - el.clientWidth),
  ).toBeLessThanOrEqual(1)
  await join.getByText("Move up").last().click()
  await expect(join.locator(".row").first()).toContainText("1. clip2")
  await page.locator(".filmItem input").first().uncheck()
  await expect(page.getByLabel("Select all")).toBeChecked({
    indeterminate: true,
  })
})

test("clearing a native selection cannot erase the next picker result", async ({
  page,
}) => {
  // Model the blocking worker finishing a release after the UI has already
  // returned to its empty state. The native smoke driver takes this path too.
  await page.addInitScript(() => {
    let pending: (() => void) | undefined
    let count = 0
    let overlap = false
    Object.assign(window, {
      isTauri: true,
      finishRelease: () => {
        pending?.()
        pending = undefined
      },
      __TAURI_INTERNALS__: {
        transformCallback: () => 1,
        invoke: async (command: string) => {
          if (command === "release_inputs")
            return new Promise<void>((resolve) => {
              pending = resolve
            })
          if (command === "choose_inputs") {
            overlap ||= !!pending
            count++
            return true
          }
          if (command === "read_inputs") {
            const name = overlap ? "cleanup-race.txt" : "file-" + count + ".txt"
            return {
              files: [
                { name, path: name, image: false, size: 1, format: "txt" },
              ],
              errors: [],
              more: false,
            }
          }
          return null
        },
      },
    })
  })
  await page.goto("/")
  const browse = page.getByText("Browse files")
  await browse.click()
  await expect(page.getByText("file-1.txt")).toBeVisible()
  await page.getByText("Clear all").click()
  await browse.click()
  await page.evaluate(() =>
    (window as unknown as { finishRelease: () => void }).finishRelease(),
  )
  await expect(page.getByText("file-2.txt")).toBeVisible()
  await expect(page.getByText("1 of 1 selected")).toBeVisible()
})
