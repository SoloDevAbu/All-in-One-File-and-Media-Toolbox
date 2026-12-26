import { test, expect } from "@playwright/test"

test("offline filters, step editing, preflight, persistence and preset export", async ({
  page,
}) => {
  await page.goto("/")
  await expect(page.locator("html")).toHaveAttribute(
    "data-offline-ready",
    "true",
  )
  await page.context().setOffline(true)
  await page.getByText("Batch Processing", { exact: true }).click()
  await page
    .locator("input[type=file]")
    .first()
    .setInputFiles(["src-tauri/icons/icon.png", "README.md"])
  await expect(page.getByText(/Incompatible input/).first()).toBeVisible()
  await page
    .getByRole("combobox", { name: "File type", exact: true })
    .selectOption("Image")
  await expect(page.getByText("1 of 1 selected")).toBeVisible()
  await expect(page.getByText(/Incompatible input/)).toHaveCount(0)
  await page.getByLabel("Step type").selectOption("metadata")
  await page.getByRole("button", { name: "Add step" }).click()
  await expect(page.getByText(/Combined with image export/)).toBeVisible()
  await page.getByTitle("Duplicate step").last().click()
  await page.getByTitle("Move up").last().click()
  await page.getByTitle("Remove step").last().click()
  await page.getByLabel("Preset name").fill("Private images")
  await page.getByRole("button", { name: "Save preset" }).click()
  await expect(page.getByText("Saved to Preset Library")).toBeVisible()
  await page.getByRole("button", { name: "Presets", exact: true }).click()
  await page.getByLabel("Search presets").fill("Private images")
  const card = page
    .locator(".presetGrid article")
    .filter({ hasText: "Private images" })
  await card.getByTitle("Favorite", { exact: true }).click()
  await expect(card.getByTitle("Unfavorite")).toBeVisible()
  const download = page.waitForEvent("download")
  await card.getByTitle("Export JSON").click()
  const file = await download
  expect(file.suggestedFilename()).toBe("toolbox-preset.json")
  const text = await (
    await import("node:fs/promises")
  ).readFile(await file.path(), "utf8")
  expect(JSON.parse(text).plan.steps).toHaveLength(2)
  expect(text).not.toContain("icon.png")
  await card.getByText("Apply").click()
  await expect(page.getByLabel("Preset name")).toHaveValue("Private images")
  await expect(page.getByRole("button", { name: "Run batch" })).toBeDisabled()
})
test("legacy migration redacts payloads and clearing history only removes rows", async ({
  page,
}) => {
  await page.goto("/")
  await page.evaluate(() =>
    localStorage.setItem(
      "history.v1",
      JSON.stringify([
        {
          id: 1700000000000,
          source: "archive.png",
          options: { operation: { tool: "info" }, suffix: "-copy" },
          status: "Completed",
          output: {
            path: "result.json",
            value: "private transcript",
            input_bytes: 950,
            output_bytes: 150,
          },
        },
      ]),
    ),
  )
  await page.getByTitle("Processing History").click()
  await expect(page.getByText("archive.png", { exact: true })).toBeVisible()
  expect(
    await page.evaluate(() => localStorage.getItem("history.v1")),
  ).toBeNull()
  await expect(page.getByText(/private transcript/)).toHaveCount(0)
  await page.getByRole("button", { name: "Reuse settings" }).click()
  await expect(page.getByLabel("Operation 1")).toHaveValue("info")
  await page.getByTitle("Processing History").click()
  await page.getByTitle("Delete record").click()
  await expect(page.getByText("No processing history yet.")).toBeVisible()
})
test("indexed history searches and pages a generated archive", async ({
  page,
}) => {
  test.setTimeout(120000)
  const n = process.env.FULL_HISTORY === "1" ? 100000 : 1000
  await page.goto("/")
  await page.getByTitle("Processing History").click()
  await expect(page.getByLabel("History retention")).toBeVisible()
  await page.waitForFunction(async () =>
    (await indexedDB.databases()).some((db) => db.name === "toolbox.library"),
  )
  await page.evaluate(async (total) => {
    const db = await new Promise<IDBDatabase>((ok, fail) => {
      const r = indexedDB.open("toolbox.library")
      r.onsuccess = () => ok(r.result)
      r.onerror = () => fail(r.error)
    })
    for (let i = 0; i < total; i += 1000)
      await new Promise<void>((ok, fail) => {
        const tx = db.transaction("history", "readwrite")
        tx.oncomplete = () => ok()
        tx.onabort = () => fail(tx.error)
        const store = tx.objectStore("history")
        for (let j = i; j < i + 1000; j++)
          store.add({
            source: "item-" + j + ".png",
            tool: "image",
            batch: Math.floor(j / 100) + 1,
            date: 1700000000000 + j,
            input: 1000,
            output: 450,
            status: "Completed",
            search: ["item", String(j), "png"],
          })
      })
    db.close()
  }, n)
  const start = Date.now()
  const search = page.getByLabel("Search history")
  await search.fill(String(n - 3))
  await expect(page.getByText("item-" + (n - 3) + ".png")).toBeVisible()
  const searchMs = Date.now() - start
  await search.fill("item")
  await expect(page.locator(".flowHistory article")).toHaveCount(50)
  const mark = Date.now()
  await page.getByRole("button", { name: "Next", exact: true }).click()
  await expect(page.getByText("item-" + (n - 51) + ".png")).toBeVisible()
  console.log("HISTORY", n, searchMs, Date.now() - mark)
  await page.getByRole("button", { name: "Previous", exact: true }).click()
  await expect(page.getByText("item-" + (n - 1) + ".png")).toBeVisible()
  if (n > 1000) {
    page.once("dialog", (d) => d.accept())
    await page.getByLabel("History retention").selectOption("1000")
    await expect
      .poll(
        () =>
          page.evaluate(
            async () =>
              new Promise<number>((resolve, reject) => {
                const open = indexedDB.open("toolbox.library")
                open.onerror = () => reject(open.error)
                open.onsuccess = () => {
                  const db = open.result
                  const count = db
                    .transaction("history")
                    .objectStore("history")
                    .count()
                  count.onsuccess = () => resolve(count.result)
                  count.onerror = () => reject(count.error)
                  db.close()
                }
              }),
          ),
        { timeout: 30000 },
      )
      .toBe(1000)
    await search.fill("5")
    await expect(page.locator(".flowHistory article")).toHaveCount(0)
  }
})
