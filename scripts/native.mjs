import { spawnSync } from "node:child_process"
import { mkdirSync, writeFileSync } from "node:fs"

mkdirSync("test-results", { recursive: true })
const binary =
  "src-tauri/target/debug/media-toolbox" +
  (process.platform === "win32" ? ".exe" : "")
const result = spawnSync(binary, { encoding: "utf8", timeout: 90000 })
const log = [result.stdout, result.stderr, result.error, result.signal]
  .filter(Boolean)
  .join("\n")
writeFileSync("test-results/native.log", log)
console.log(log)
if (process.env.GITHUB_ACTIONS && result.status !== 0) {
  console.log("::error::" + log.replace(/[\r\n]/g, " ").slice(-1600))
}
if (result.status !== 0 || !result.stdout.includes("Native interaction passed"))
  process.exitCode = 1
