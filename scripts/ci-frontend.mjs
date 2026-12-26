// Reuse one frontend inside a single native job. A normal Tauri invocation
// still runs pnpm build. Do not share dist, this record or node_modules.
import { createHash } from "node:crypto"
import { execFileSync } from "node:child_process"
import { lstatSync, readFileSync, readdirSync, writeFileSync } from "node:fs"
import { join } from "node:path"

const stamp = "node_modules/.toolbox-frontend"
// Tauri exports the OS field of the Rust target triple (e.g. aarch64-apple-darwin).
const platform = process.platform === "win32" ? "windows" : process.platform
const git = (...args) => execFileSync("git", args, { encoding: "utf8" }).trim()
const hash = createHash("sha256")

function include(path) {
  const info = lstatSync(path)
  if (info.isDirectory()) {
    for (const entry of readdirSync(path).sort()) include(join(path, entry))
  } else if (info.isFile()) {
    hash.update(JSON.stringify([path, info.size])).update(readFileSync(path))
  } else {
    throw new Error("Unexpected frontend file type at " + path)
  }
}

const mode = process.argv[2]
if (!["record", "verify"].includes(mode)) throw new Error("Expected record or verify")
if (process.env.TAURI_ENV_PLATFORM && process.env.TAURI_ENV_PLATFORM !== platform) {
  const message = `Frontend built for ${platform}, Tauri requires ${process.env.TAURI_ENV_PLATFORM}`
  if (process.env.GITHUB_ACTIONS) console.error("::error::" + message)
  throw new Error(message)
}

hash.update(JSON.stringify([
  platform, process.arch, process.version, git("rev-parse", "HEAD"),
  process.env.GITHUB_RUN_ID, process.env.GITHUB_RUN_ATTEMPT, process.env.GITHUB_JOB,
]))
// Include the working sources too, so a dirty checkout cannot silently reuse
// an earlier build. Vite selects the native font based on the platform.
for (const path of ["src", "index.html", "panel.html", "package.json", "pnpm-lock.yaml", "tsconfig.json", "vite.config.ts", "dist"]) include(path)
for (const dir of ["dist/native", "dist"]) {
  if (!lstatSync(join(dir, "index.html")).isFile()) throw new Error("Missing frontend entry")
}
const fingerprint = hash.digest("hex")
if (mode === "record") writeFileSync(stamp, fingerprint)
else if (readFileSync(stamp, "utf8") !== fingerprint)
  throw new Error("Frontend inputs or built assets changed since validation")
console.log(mode, platform, fingerprint)
