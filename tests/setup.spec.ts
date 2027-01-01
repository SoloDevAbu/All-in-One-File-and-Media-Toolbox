import { test, expect, type Page } from "@playwright/test"

async function disconnectAfterLoad(page: Page) {
  // A visible dashboard can precede completion of local dynamic imports.
  await expect(page.locator("html")).toHaveAttribute(
    "data-offline-ready",
    "true",
  )
  await page.context().setOffline(true)
}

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
  await disconnectAfterLoad(page)
  await page.getByTitle("Collapse sidebar").click()
  await page.getByTitle("Expand sidebar").click()
  await page.getByLabel("Filter categories").fill("audio")
  await expect(page.getByTitle("Video Tools")).toHaveCount(0)
  await page.getByTitle("Audio Tools").click()
  await page.getByTitle("Clear filter").click()
  await expect(page.getByText("Audio Converter")).toBeVisible()
  await page.getByTitle("PDF Tools", { exact: true }).click()
  await expect(page.getByText("Merge PDFs")).toBeVisible()
  await page.getByTitle("Document Tools").click()
  await expect(
    page.getByText("Document Converter", { exact: true }),
  ).toBeVisible()
  await page.getByTitle("Archive Tools").click()
  await expect(page.getByText("Archive Extractor")).toBeVisible()
  await page.getByTitle("OCR & AI Tools").click()
  await expect(page.getByText("Text Recognition")).toBeVisible()
  await expect(page.getByText("Background Remover")).toBeVisible()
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
  await disconnectAfterLoad(page)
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
      // Wait for responsive preview layout and hit-testing before dragging.
      await handle.hover()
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

test("media settings and timeline work offline without pretending to export", async ({
  page,
}) => {
  // Exercise a slow local preview server while retaining the offline interactions.
  await page.route("**/assets/Studio-*.js", async (route) => {
    await new Promise((resolve) => setTimeout(resolve, 440))
    await route.continue()
  })
  await page.goto("/")
  await page.getByText("Browse files").waitFor()
  await disconnectAfterLoad(page)
  await page.getByLabel("Search all tools").fill("video compressor")
  await page.getByText("Video Compressor", { exact: true }).first().click()
  await page.getByLabel("Container").selectOption("webm")
  await expect(page.getByLabel("Video encoder")).toHaveValue("vp9")
  await expect(
    page.getByLabel("Video encoder").locator('option[value="h264"]'),
  ).toHaveCount(0)
  await page.getByLabel("Quality preset").selectOption("Social Media")
  await page.getByRole("button", { name: "Edit", exact: true }).click()
  await expect(page.getByLabel("Width (px)")).toHaveValue("1080")
  await page.getByTitle("Audio Tools").click()
  await page.getByText("Audio Trimmer", { exact: true }).first().click()
  const buffer = Buffer.alloc(32044)
  buffer.write("RIFF")
  buffer.writeUInt32LE(buffer.length - 8, 4)
  buffer.write("WAVEfmt ", 8)
  buffer.writeUInt32LE(16, 16)
  buffer.writeUInt16LE(1, 20)
  buffer.writeUInt16LE(1, 22)
  buffer.writeUInt32LE(8000, 24)
  buffer.writeUInt32LE(16000, 28)
  buffer.writeUInt16LE(2, 32)
  buffer.writeUInt16LE(16, 34)
  buffer.write("data", 36)
  buffer.writeUInt32LE(32000, 40)
  await page
    .locator("input[type=file]")
    .first()
    .setInputFiles({ name: "tone.wav", mimeType: "audio/wav", buffer })
  await page.getByLabel("Seek timeline").click()
  await page.getByText("In [I]", { exact: true }).click()
  await expect(page.getByLabel("Start (s)")).not.toHaveValue("0")
  await page.getByText("Full clip", { exact: true }).click()
  await expect(page.getByLabel("Start (s)")).toHaveValue("0")
  await expect(page.getByRole("button", { name: "Export MP3" })).toBeDisabled()
  const player = await page.locator("video").elementHandle()
  await page.getByTitle("GIF Tools").click()
  await expect(page.locator("video")).toHaveCount(0)
  expect(await player.evaluate((video) => video.hasAttribute("src"))).toBe(
    false,
  )
  await player.dispose()
  await page.getByText("GIF Compressor", { exact: true }).first().click()
  await expect(page.getByLabel("Palette colors")).toHaveValue("96")
  await page.getByLabel("Dither gradients").uncheck()
  await expect(page.getByLabel("Dither gradients")).not.toBeChecked()
})

test("PDF workspaces and settings remain accessible offline", async ({
  page,
}) => {
  await page.goto("/")
  await page.getByTitle("PDF Tools", { exact: true }).click()
  await expect(page.locator(".cards .card")).toHaveCount(15)
  await page.getByText("Compress PDF", { exact: true }).click()
  const preset = page.getByLabel("Compression preset")
  await expect(preset).toHaveValue("Maximum Quality")
  await disconnectAfterLoad(page)
  await preset.selectOption("Balanced")
  await expect(page.getByLabel("Allow lossy JPEG compression")).toBeChecked()
  await page.getByTitle("Undo", { exact: true }).click()
  await expect(preset).toHaveValue("Maximum Quality")
  await page.getByTitle("Redo", { exact: true }).click()
  await expect(preset).toHaveValue("Balanced")
  await page.getByTitle("Reset edits").click()
  await expect(preset).toHaveValue("Maximum Quality")
  await expect(page.getByRole("button", { name: "Export PDF" })).toBeDisabled()
  await page.getByLabel("Search all tools").fill("Watermark PDF")
  await page.getByText("Watermark PDF", { exact: true }).click()
  await page.getByLabel("Text watermark").fill("Internal")
  await page.getByLabel("Number pages").check()
  await page.getByTitle("PDF Tools", { exact: true }).click()
  await page.getByText("Protect PDF", { exact: true }).click()
  await page.getByLabel("New password").fill("local-example")
  await page.getByTitle("PDF Tools", { exact: true }).click()
  expect(await page.evaluate(() => JSON.stringify(localStorage))).not.toContain(
    "local-example",
  )
})

test("document workspaces are discoverable offline and gate native exports", async ({
  page,
}) => {
  await page.goto("/")
  await page.getByTitle("Document Tools").click()
  await expect(page.locator(".cards .card")).toHaveCount(4)
  await disconnectAfterLoad(page)
  for (const name of [
    "Document Converter",
    "Spreadsheet Converter",
    "Extract Document Text",
    "Presentation Converter",
  ]) {
    await page.getByLabel("Search all tools").fill(name)
    await page.getByText(name, { exact: true }).click()
    await expect(page.locator(".docStudio .exportAction button")).toBeDisabled()
    await expect(
      page.getByText("Document processing requires the desktop app."),
    ).toBeVisible()
  }
})
test("archive, rename and metadata settings remain usable offline", async ({
  page,
}, info) => {
  await page.goto("/")
  await page.getByTitle("Archive Tools").click()
  await page.getByText("Archive Manager", { exact: true }).click()
  await disconnectAfterLoad(page)
  await page
    .locator("input[type=file]")
    .first()
    .setInputFiles(["src-tauri/icons/icon.png", "README.md"])
  await expect(page.getByText("2 of 2 selected")).toBeVisible()
  await page.getByLabel("Archive format").selectOption("gz")
  await expect(page.getByText(/GZIP compresses a single file/)).toBeVisible()
  await expect(
    page.getByRole("button", { name: "Create archive" }),
  ).toBeDisabled()
  await page.screenshot({ path: info.outputPath("archive.png") })
  await page.getByRole("button", { name: "Extract", exact: true }).click()
  await page.getByLabel("Expanded MiB").fill("256")
  await expect(
    page.getByRole("button", { name: "Browse contents" }),
  ).toBeDisabled()
  for (const name of [
    "Bulk File Renamer",
    "Metadata Manager",
    "Metadata Remover",
  ]) {
    await page.getByLabel("Search all tools").fill(name)
    await page.getByText(name, { exact: true }).click()
    await expect(page.getByRole("heading", { name })).toBeVisible()
    if (name.startsWith("Bulk")) {
      await page.getByRole("button", { name: "Add rule" }).click()
      await page.getByLabel("Rule 2", { exact: true }).selectOption("template")
      await page.getByTitle("Move up").last().click()
      await expect(page.getByLabel("Rule 1", { exact: true })).toHaveValue(
        "template",
      )
      await page.getByRole("button", { name: "Undo", exact: true }).click()
      await expect(page.getByLabel("Rule 1", { exact: true })).toHaveValue(
        "number",
      )
      await page.screenshot({ path: info.outputPath("rename.png") })
      await page.getByRole("button", { name: "Reset", exact: true }).click()
      await expect(
        page.getByRole("button", { name: "Review changes" }),
      ).toBeDisabled()
    } else {
      await expect(page.getByLabel("Find metadata")).toBeVisible()
      await page.keyboard.press("Control+f")
      await expect(page.getByLabel("Find metadata")).toBeFocused()
      await expect(page.locator(".ft-action")).toBeDisabled()
      if (name === "Metadata Manager")
        await page.screenshot({ path: info.outputPath("metadata.png") })
    }
  }
})

test("offline recognition and foreground tools expose real desktop boundaries", async ({
  page,
}) => {
  await page.goto("/")
  await disconnectAfterLoad(page)
  await page.getByLabel("Search all tools").fill("recognition")
  await page.getByText("Text Recognition", { exact: true }).click()
  await page.getByLabel("Enhance contrast").check()
  await page.getByLabel("PDF pages").fill("2-4")
  await page.getByLabel("Export format").selectOption("pdf")
  await expect(page.getByText(/Adds invisible text/)).toBeVisible()
  await expect(
    page.getByRole("button", { name: "Recognize text" }),
  ).toBeDisabled()
  await page.getByLabel("Search all tools").fill("background remover")
  await page.getByText("Background Remover", { exact: true }).click()
  await page.getByLabel("Background", { exact: true }).selectOption("solid")
  await expect(page.getByLabel("Background color")).toBeVisible()
  await page.getByLabel("Background", { exact: true }).selectOption("blur")
  await expect(page.getByRole("slider", { name: /Blur radius/ })).toBeVisible()
  await expect(
    page.getByRole("button", { name: "Remove background" }),
  ).toBeDisabled()
})
