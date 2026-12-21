// Included only in an instrumented native-smoke release.
;(async () => {
  const invoke = window.__TAURI_INTERNALS__.invoke
  const report = (sample) => invoke("measure", { sample })
  const frame = () => new Promise(requestAnimationFrame)
  const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms))
  const now = () => performance.now()
  async function waitFor(find) {
    const start = now()
    while (!find()) {
      if (now() - start > 120000) throw Error("Timed out waiting for " + find)
      if (document.querySelector("[role=alert]"))
        throw Error(document.querySelector("[role=alert]").textContent)
      await frame()
    }
  }
  const button = (name) =>
    [...document.querySelectorAll("button")].find(
      (b) => b.textContent.includes(name) && !b.disabled,
    )
  const percentile = (values, p) =>
    values.slice().sort((a, b) => a - b)[Math.ceil(values.length * p) - 1]
  try {
    await waitFor(() => button("Browse files"))
    await frame()
    await frame()
    await report({ ready: true })
    // Report only after the original interactive marker and two frames.
    const navigation = performance.getEntriesByType("navigation")[0]
    await report({
      dom_interactive_ms: navigation?.domInteractive,
      dom_content_ms: navigation?.domContentLoadedEventEnd,
      render_start_ms:
        performance.getEntriesByName("toolbox-render")[0]?.startTime,
      page_sample_ms: now(),
    })
    await sleep(70000)
    await report({ active: true })
    const start = now()
    button("Browse files").click()
    await waitFor(
      () =>
        document.querySelector(".fileList") &&
        !document.querySelector("[aria-busy=true]"),
    )
    const list = document.querySelector(".fileList")
    const count = Number(
      document.querySelector(".fileHead strong").textContent.split(" ")[0],
    )
    const selection_ms = now() - start
    const rendered = document.querySelectorAll(".fileList .file").length
    const frames = []
    let last = await frame()
    for (let i = 1; i <= 90; i++) {
      list.scrollTop = (list.scrollHeight * i) / 90
      const stamp = await frame()
      frames.push(stamp - last)
      last = stamp
    }
    button("Checksum Generator").click()
    await waitFor(() => button("Generate checksums"))
    const begin = now()
    button("Generate checksums").click()
    const latency = []
    let finished
    let previousFrame = begin
    let processing_max_gap_ms = 0
    function heartbeat() {
      const t = now()
      processing_max_gap_ms = Math.max(processing_max_gap_ms, t - previousFrame)
      previousFrame = t
      if (finished === undefined) requestAnimationFrame(heartbeat)
    }
    requestAnimationFrame(heartbeat)
    const completion = waitFor(
      () =>
        Number(document.querySelector(".jobsList")?.dataset.count) === count &&
        document.querySelector(".Completed") &&
        !document.querySelector("aside b, [aria-busy=true]"),
    ).then(() => {
      finished = now() - begin
    })
    for (let i = 0; i < 30; i++) {
      const before = now()
      const toggle = document.querySelector('header button[title$="sidebar"]')
      const old = toggle.title
      toggle.click()
      await waitFor(() => toggle.title !== old)
      await frame()
      latency.push(now() - before)
    }
    await completion
    if (document.querySelector(".Failed, [data-failed=true]"))
      throw Error("Queue failure")
    const jobs = document.querySelector(".jobsList")
    const jobs_rendered = jobs.querySelectorAll(".job").length
    jobs.scrollTop = jobs.scrollHeight
    await waitFor(() =>
      jobs.querySelector('[data-index="' + (count - 1) + '"]'),
    )
    await report({
      processing_max_gap_ms,
      jobs_rendered,
      count,
      selection_ms,
      rendered,
      queue_ms: finished,
      scroll_fps: 90000 / frames.reduce((a, b) => a + b, 0),
      scroll_max_ms: Math.max(...frames),
      interaction_p95_ms: percentile(latency, 0.95),
      interaction_max_ms: Math.max(...latency),
    })
    // Release the test selection and session jobs, keeping normal history.
    button("Clear finished").click()
    await waitFor(() => !button("Clear finished"))
    button("Dashboard").click()
    await waitFor(() => button("Clear all"))
    button("Clear all").click()
    await waitFor(() => button("Browse files"))
    const cycles = count >= 10000 ? 30 : 5
    for (let i = 0; i < cycles; i++) {
      button("Settings").click()
      await waitFor(() => document.querySelector(".panel.settings"))
      button("Dashboard").click()
      await waitFor(() => button("Browse files"))
      await frame()
    }
    await report({ recovery_cycles: cycles })
    await sleep(3500)
    await invoke("finish_smoke", { passed: true })
  } catch (error) {
    await report({ failure: String(error) })
    await invoke("finish_smoke", { passed: false })
  }
})()
