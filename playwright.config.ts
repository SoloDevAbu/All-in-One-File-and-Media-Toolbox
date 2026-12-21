import { defineConfig } from "@playwright/test"

const baseURL = "http://127.0.0.1:4173"
export default defineConfig({
  testDir: "./tests",
  testMatch: "**/*.spec.ts",
  reporter: [
    ["list"],
    ["html", { open: "never" }],
    ...(process.env.GITHUB_ACTIONS ? [["github"] as ["github"]] : []),
  ],
  use: {
    baseURL,
    launchOptions: { executablePath: process.env.PLAYWRIGHT_CHROMIUM_EXECUTABLE_PATH },
    trace: "retain-on-failure",
    screenshot: "only-on-failure",
  },
  webServer: { command: "pnpm preview --host 127.0.0.1 --port 4173 --strictPort --bypass-lock", url: baseURL },
})
