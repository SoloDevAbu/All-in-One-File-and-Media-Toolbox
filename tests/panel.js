;(async () => {
  const invoke = window.__TAURI_INTERNALS__.invoke
  const report = (key) => invoke("panel", { key: "probe:" + key })
  try {
    await invoke("read_jobs")
    await report("error unsafe reader")
    return
  } catch {}
  let last
  const check = () => {
    const status = document.querySelector("#summary")?.textContent
    const stage = document.body.classList.contains("error")
      ? "error " + status
      : status?.startsWith("Completed")
        ? "complete"
        : document.querySelector('[data-key^="run:"][data-key$=":compress"]')
          ? "actions"
          : !document.querySelector("main")?.hidden
            ? "expanded"
            : document.querySelector("[data-key=pin][aria-pressed]")
              ? "compact"
              : ""
    if (stage && stage !== last) {
      last = stage
      void report(stage.slice(0, 100))
    }
  }
  new MutationObserver(check).observe(document.body, {
    subtree: true,
    childList: true,
    attributes: true,
  })
  check()
})()
