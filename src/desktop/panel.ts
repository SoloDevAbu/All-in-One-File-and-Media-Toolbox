import { invoke } from "@tauri-apps/api/core"
import { listen } from "@tauri-apps/api/event"
import type { Snapshot } from "./controller"
import "./panel.css"

const $ = (selector: string) => document.querySelector<HTMLElement>(selector)!
const send = (key: string) =>
  invoke("panel", { key }).catch((e) => {
    $("#summary").textContent = String(e)
  })
let wide = false,
  signature = ""
function render(s: Snapshot) {
  wide = s.expanded
  document.body.className =
    s.theme + (s.drag ? " drag" : "") + (s.error ? " error" : "")
  $("main").hidden = !wide
  $("#more").setAttribute("aria-expanded", String(wide))
  $("#more").title = wide ? "Collapse" : "Expand"
  $("#more").dataset.key = wide ? "collapse" : "expand"
  $('[data-key="pin"]').setAttribute("aria-pressed", String(s.pin))
  $("#summary").textContent = s.drag
    ? "Release to add files"
    : s.status || s.name || "Drop files or folders"
  $("#summary").title = $("#summary").textContent || ""
  $("#name").textContent = s.name || "Drop files or folders"
  $("#name").title = s.name || ""
  $("#detail").textContent = s.detail || "Local processing · Offline"
  $("#detail").title = s.detail || ""
  $("#pick").dataset.key = s.id ? "clear" : "browse"
  $("#pick").textContent = s.id ? "Clear" : "Browse"
  $("#queue").textContent =
    (s.paused ? "Paused" : "Queue") + (s.queue ? " · " + s.queue : "")
  $("#feedback").hidden = !s.status
  $("#feedback span").textContent = s.status
  $("#feedback span").title = s.status
  $("#feedback button").hidden = !s.running
  const bar = $("progress") as HTMLProgressElement
  bar.hidden = !s.running
  bar.value = s.progress
  $("#heading").textContent = s.id ? "Suggested actions" : "Quick actions"
  if (!wide) {
    if (signature) $("#actions").replaceChildren()
    signature = ""
    return
  }
  if (!s.list) {
    for (const btn of document.querySelectorAll<HTMLButtonElement>(
      '[data-key^="run:"]',
    ))
      btn.disabled = s.running
    return
  }
  const key = JSON.stringify([s.id, s.running, s.list, s.detail])
  if (signature === key) return
  signature = key
  const container = $("#actions")
  container.replaceChildren()
  function row(label: string, k: string, tag: string) {
    const b = document.createElement("button")
    b.title = label
    b.dataset.key = k
    const text = document.createElement("span")
    text.textContent = label
    const meta = document.createElement("small")
    meta.textContent = tag
    if (["inspect", "batch", "rename"].includes(k)) meta.className = "open"
    b.append(text, meta)
    b.disabled = s.running && k.startsWith("run:")
    container.append(b)
  }
  if (s.id && s.detail.startsWith("Archive"))
    row("Inspect contents", "inspect", "Open")
  if (s.id && s.list.length > 10 && s.detail.includes(" files"))
    row("Batch Processing", "batch", "Open")
  if (s.id && s.detail.includes(" files"))
    row("Bulk File Renamer", "rename", "Review")
  for (const a of s.list) {
    if (!s.id && a.group === "Quick action") continue
    row(
      a.label,
      s.id ? "run:" + s.id + ":" + a.id : "browse",
      s.id ? (a.group === "Quick action" ? "Run →" : a.group) : "Browse →",
    )
    const b = container.lastElementChild as HTMLButtonElement
    if (!s.id) b.dataset.key = "choose:" + a.id
    if (a.group === "Favorite" || a.group === "Selected") b.className = "star"
  }
  if (s.id && !container.querySelector('[data-key="batch"]'))
    row("Batch Processing", "batch", "Open")
  if (!container.childElementCount) row("Choose files", "browse", "Browse →")
  container.scrollTop = 0
}
document.addEventListener("click", (e) => {
  const key = (e.target as Element).closest("button")?.dataset.key
  if (key) void send(key)
})
$("#handle").addEventListener("mousedown", (e) => {
  if (e.button === 0) void send("drag")
})
window.addEventListener("keydown", (e) => {
  if (e.key === "Escape") void send(wide ? "collapse" : "hide")
})
void listen<Snapshot>("snapshot", (e) => render(e.payload)).then(() =>
  send("ready"),
)
