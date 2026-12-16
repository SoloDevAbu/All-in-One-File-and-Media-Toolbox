import { test, expect } from "@playwright/test"

test("bundled UI loads locally and works offline", async ({ page, context, baseURL }, info) => {
  const external: string[] = []
  await context.route("**/*", route => {
    const url = new URL(route.request().url())
    if (url.origin === baseURL) return route.continue()
    external.push(url.href)
    return route.abort()
  })
  await page.goto("/")
  await expect(page.getByRole("heading")).toHaveText("File & Media Toolbox")
  await page.screenshot({ path: info.outputPath("preview.png") })
  await context.setOffline(true)
  await page.getByRole("button", { name: "Run setup check" }).click()
  await expect(page.getByRole("status")).toHaveText("Browser check passed")
  await page.screenshot({ path: info.outputPath("checked.png") })
  expect(external).toEqual([])
})
