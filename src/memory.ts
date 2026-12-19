import { jobCount, subscribe } from "./jobs"

// WebView2's low-memory policy is a hint. Never ask it to discard caches
// during a render, playback, or interaction. No recurring timer while idle.
export function watchIdle(hint: (idle: boolean) => void) {
  let idle = false
  let busy = jobCount() > 0
  let timer: ReturnType<typeof setTimeout> | undefined
  function rest() {
    for (const player of document.querySelectorAll("audio,video")) {
      if (player instanceof HTMLMediaElement && !player.paused) return
    }
    idle = true
    hint(true)
  }
  function wake() {
    clearTimeout(timer)
    if (idle) {
      idle = false
      hint(false)
    }
    if (!busy) timer = setTimeout(rest, 5000)
  }
  const stop = subscribe(() => {
    if (busy === (jobCount() > 0)) return
    busy = jobCount() > 0
    wake()
  })
  const events = ["pointerdown", "keydown", "wheel", "focus", "drop", "play", "pause", "emptied"]
  events.forEach((name) =>
    window.addEventListener(name, wake, { passive: true, capture: true }),
  )
  // A newly opened dashboard has no editing state. Allow first paint to
  // settle, then use the longer grace period after user activity.
  if (!busy) timer = setTimeout(rest, 2000)
  return () => {
    stop()
    clearTimeout(timer)
    events.forEach((name) => window.removeEventListener(name, wake, true))
    if (idle) hint(false)
  }
}
