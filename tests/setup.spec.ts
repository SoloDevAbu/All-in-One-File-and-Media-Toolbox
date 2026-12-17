import { test, expect } from "@playwright/test"

test("bundled dashboard and file selection work offline", async ({
  page,
  context,
  baseURL,
}, info) => {
  const external: string[] = []
  const errors: string[] = []
  page.on("pageerror", (e) => errors.push(e.message))
  await context.route("**/*", (route) => {
    const url = new URL(route.request().url())
    if (url.origin === baseURL) return route.continue()
    external.push(url.href)
    return route.abort()
  })
  await page.goto("/")
  await expect(page.getByRole("heading", { name: "Dashboard" })).toBeVisible()
  await page.evaluate(() => document.fonts.ready)
  await page.screenshot({
    animations: "disabled",
    path: info.outputPath("dashboard.png"),
  })
  await context.setOffline(true)
  await page.getByTitle("Collapse sidebar").click()
  await page.getByTitle("Expand sidebar").click()
  await page.getByLabel("Filter categories").fill("audio")
  await expect(page.getByTitle("Video Tools")).toHaveCount(0)
  await page.getByTitle("Audio Tools").click()
  await page.getByTitle("Clear filter").click()
  await expect(page.getByText("Coming soon")).toBeVisible()
  await page.getByLabel("Search all tools").fill("webp")
  await page.getByText("Image Converter").click()
  await page.getByLabel("Output format").selectOption("webp")
  await page
    .locator("input[type=file]")
    .first()
    .setInputFiles(["src-tauri/icons/icon.png", "README.md"])
  await expect(page.getByText("2 of 2 selected")).toBeVisible()
  await page.getByTitle("Remove README.md").click()
  await page.getByLabel("Select all").uncheck()
  await expect(page.getByText("0 of 1 selected")).toBeVisible()
  await page.getByText("Clear all").click()
  await page.getByTitle("Settings").click()
  await page.getByText("Dark", { exact: true }).click()
  await page.getByLabel("Filename suffix").fill("-new")
  await page.screenshot({
    animations: "disabled",
    path: info.outputPath("settings.png"),
  })
  await page.getByTitle("Dashboard").click()
  await page.setViewportSize({ width: 880, height: 680 })
  await page.screenshot({
    animations: "disabled",
    path: info.outputPath("dark.png"),
  })
  expect(errors).toEqual([])
  expect(external).toEqual([])
})

test("ten thousand inputs mount only visible rows and overscan", async ({
  page,
}) => {
  await page.goto("/")
  await page.getByText("Browse files").waitFor()
  await page
    .locator("input[type=file]")
    .first()
    .evaluate((input) => {
      const transfer = new DataTransfer()
      for (let i = 0; i < 10000; i++)
        transfer.items.add(new File([], "sample-" + i + ".txt"))
      ;(input as HTMLInputElement).files = transfer.files
      input.dispatchEvent(new Event("change", { bubbles: true }))
    })
  await expect(page.getByText("10000 of 10000 selected")).toBeVisible()
  const list = page.locator(".fileList")
  await expect(list.getByTitle("Remove sample-0.txt")).toBeVisible()
  await list.evaluate((node) => {
    node.scrollTop = node.scrollHeight
  })
  await list.getByTitle("Remove sample-9999.txt").click()
  await expect(page.getByText("9999 of 9999 selected")).toBeVisible()
  expect(await list.locator(".file").count()).toBeLessThan(32)
})

test("image tools share file selection and non-destructive controls offline", async ({
  page,
  context,
}, info) => {
  await page.setViewportSize({ width: 1440, height: 920 })
  await page.goto("/")
  await page.getByTitle("Image Tools").click()
  await page.getByText("Image Compressor").click()
  await page
    .locator("input[type=file]")
    .first()
    .setInputFiles("tests/fixtures/afterglow.svg")
  await page.getByLabel("Before and after").waitFor()
  await context.setOffline(true)
  await page.getByLabel("Compression preset").selectOption("Web Optimized")
  await page.getByLabel("Target file size").check()
  await page.getByLabel("Maximum size (KiB)").fill("128")
  await page.getByLabel("Before and after").focus()
  await page.keyboard.press("ArrowRight")
  await expect(page.getByLabel("Before and after")).toHaveValue("51")
  await page.screenshot({ path: info.outputPath("compress.png") })
  for (const [name, query] of [
    ["Image Resizer", "percentage"],
    ["Image Converter", "webp"],
    ["Crop & Transform", "straighten"],
  ]) {
    await page.getByLabel("Search all tools").fill(query)
    await page.getByText(name).click()
    await expect(page.getByText("1 of 1 selected")).toBeVisible()
    if (name.includes("Resizer")) {
      await page.getByLabel("Size preset").selectOption("Thumbnail")
      await page.getByTitle("Lock aspect ratio").click()
      await page.getByLabel("Max width").fill("640")
      await expect(page.getByLabel("Max height")).toHaveValue("360")
      await page.getByRole("button", { name: "Output", exact: true }).click()
      await page.getByLabel("Filename pattern").fill("{name}-{n}")
      await page.getByRole("button", { name: "Resize", exact: true }).click()
    } else if (name.includes("Converter")) {
      await page.getByLabel("Output format").selectOption("jpg")
      await expect(page.getByLabel("Background")).toBeVisible()
    } else {
      await page.getByLabel("Aspect ratio").selectOption("1")
      const handle = page.locator('[data-handle="se"]')
      const rect = (await handle.boundingBox())!
      const width = await page.getByLabel("Width", { exact: true }).inputValue()
      await page.mouse.move(rect.x + 4, rect.y + 4)
      await page.mouse.down()
      await page.mouse.move(rect.x - 35, rect.y - 35, { steps: 5 })
      await page.mouse.up()
      await expect(page.getByLabel("Width", { exact: true })).not.toHaveValue(
        width,
      )
      await page.getByTitle("Zoom in").click()
      await page.getByTitle("Fit to preview").click()
      await page.getByTitle("Rotate right 90°").click()
      await page.keyboard.press("Control+z")
      await expect(page.getByLabel("Angle (degrees)")).toHaveValue("0")
      await page.keyboard.press("Control+Shift+z")
      await expect(page.getByLabel("Angle (degrees)")).toHaveValue("90")
      await page.getByText("Edit crop on image").click()
    }
    await page.screenshot({
      path: info.outputPath(name.split(" ").at(-1) + ".png"),
    })
  }
})
