// Injected only in the native-smoke executable. Run the actual packaged panel
// and its restricted bridge, including an attempted unauthorized queue read.
;(async () => {
  const invoke = window.__TAURI_INTERNALS__.invoke
  const desk = (kind, more = {}) =>
    invoke("desktop", { request: { kind, ...more } })
  const tap = (step) => desk("probe", { step })
  const read = () => window.desktopStage
  const sleep = (ms) => new Promise((r) => setTimeout(r, ms))
  async function wait(test, label) {
    const end = Date.now() + 19000
    while (Date.now() < end) {
      if (test()) return
      if (read()?.startsWith("error")) throw Error(read())
      await sleep(80)
    }
    throw Error(
      label + " (" + read() + ") " + document.body.innerText.slice(-350),
    )
  }
  const stage = async (name) => {
    await invoke("measure", { sample: { desktop: name } })
    if (name !== "processing") await sleep(window.measureDesktop ? 3600 : 1000)
  }
  const before = localStorage.getItem("desktop.v1")
  const pos = localStorage.getItem("desktop.position")
  let passed = false
  try {
    const toggle = () =>
      document.querySelector('[aria-label="Toggle Drop Zone"]')
    await wait(toggle, "main")
    await stage("main")
    toggle().click()
    await wait(() => read() === "compact", "panel availability")
    await stage("compact")
    await tap("expand")
    await wait(() => read() === "expanded", "expand")
    await stage("both")
    await desk("fixture")
    await wait(() => read() === "actions", "load suggested actions")
    await stage("actions")
    await desk("toggleMain")
    await stage("panel")
    await stage("processing")
    await tap("process")
    await wait(() => read() === "complete", "staged export")
    await stage("recovered")
    await tap("verify")
    await desk("hide")
    await stage("tray")
    await desk("main")
    await tap("settings")
    await wait(() => document.querySelector(".deskSettings"), "settings")
    document.querySelector(".deskSettings").scrollIntoView({ block: "center" })
    await stage("settings")
    for (let i = 0; i < 5; i++) {
      await tap("hidden")
      window.desktopStage = ""
      toggle().click()
      await wait(() => read() === "compact" || read() === "complete", "reopen")
      await desk("display", {
        expanded: false,
        pin: false,
        opacity: 90,
        width: 320,
        position: [99999, -99999],
      })
      await desk("hide")
      await sleep(300)
    }
    await stage("settled")
    passed = true
  } catch (e) {
    await invoke("measure", { sample: { failure: String(e) } })
  } finally {
    for (const [k, v] of [
      ["desktop.v1", before],
      ["desktop.position", pos],
    ])
      if (v === null) localStorage.removeItem(k)
      else localStorage.setItem(k, v)
    await invoke("finish_smoke", { passed })
  }
})()
