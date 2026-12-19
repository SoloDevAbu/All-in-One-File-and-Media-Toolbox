;(async () => {
  const invoke = window.__TAURI_INTERNALS__.invoke
  const wait = async (find) => {
    for (let i = 0; i < 100; i++) {
      const result = find()
      if (result) return result
      await new Promise((resolve) => setTimeout(resolve, 50))
    }
    throw new Error("Timed out: " + document.body.innerText)
  }
  const click = async (name) =>
    (
      await wait(() =>
        [...document.querySelectorAll("button")].find(
          (b) => b.textContent.includes(name) && !b.disabled,
        ),
      )
    ).click()
  const clickPause = async (sample) => {
    const pause = await wait(() => document.querySelector('[title="Pause"]'))
    pause.click()
    await wait(() => sample.paused)
  }
  const see = async (name) => {
    await wait(
      () =>
        document.querySelector(".art img")?.naturalWidth > 0 &&
        !document.querySelector(".stage [role=status]"),
    )
    if (window.captureTools) {
      await new Promise((resolve) => setTimeout(resolve, 550))
      await invoke("measure", { sample: { capture: name } })
      await new Promise((resolve) => setTimeout(resolve, 950))
    }
  }
  let passed = false
  try {
    await click("Browse files")
    await wait(() => document.body.innerText.includes("sample.png"))
    await click("Image Converter")
    await see("convert")
    await click("Convert images")
    await wait(
      () =>
        document.querySelector(".Completed") &&
        document.querySelector(".result p")?.textContent.endsWith(".png"),
    )
    await click("Dashboard")
    await click("Checksum Generator")
    await click("Generate checksums")
    await wait(
      () =>
        document.querySelectorAll(".Completed").length === 2 &&
        /^[a-f0-9]{64}$/.test(
          document.querySelector(".result code")?.textContent,
        ),
    )
    await click("Dashboard")
    await click("File Information")
    await click("Inspect files")
    await wait(() =>
      document
        .querySelector(".result dl")
        ?.textContent.includes(window.captureTools ? "1440 × 960" : "12 × 12"),
    )
    let images = 1
    for (const [title, button, screen] of [
      ["Image Compressor", "Compress images", "compress"],
      ["Image Resizer", "Resize images", "resize"],
      ["Crop & Transform", "Export images", "crop"],
    ]) {
      await click("Dashboard")
      await click(title)
      await wait(() => document.querySelector(".art img")?.naturalWidth > 0)
      if (screen === "compress") {
        await click("Measure size")
        await wait(() =>
          document.querySelector(".measure small")?.textContent.includes("%"),
        )
      }
      if (screen === "crop")
        await wait(() => document.querySelector(".cropBox"))
      await see(screen)
      if (screen === "crop") {
        document.querySelector('[title="Rotate right 90°"]').click()
        await wait(() =>
          document
            .querySelector(".measure strong")
            ?.textContent.includes(
              window.captureTools ? "768 × 1152" : "10 × 10",
            ),
        )
      }
      images++
      await click(button)
      await wait(
        () =>
          document.querySelector(".jobsList") &&
          document
            .querySelector(".imageTotals")
            ?.textContent.includes(images + " completed") &&
          !document.querySelector("aside b,[data-failed=true]"),
      )
    }
    let mediaCount = 0
    for (const [title, kind, format] of [
      ["Video Compressor", "video", "MP4"],
      ["Audio Converter", "audio", "MP3"],
      ["GIF Compressor", "gif", "GIF"],
    ]) {
      await click("Dashboard")
      await click("Clear all")
      await wait(() => document.body.innerText.includes("Browse files"))
      await invoke("media_fixture", { kind })
      await wait(() =>
        document.body.innerText.includes(
          kind === "video"
            ? "Golden hour.mp4"
            : kind === "audio"
              ? "Evening theme.wav"
              : "Golden hour.gif",
        ),
      )
      await click(title)
      await wait(() => document.querySelector(".timeline"))
      await wait(() =>
        kind === "audio"
          ? document.querySelector(".soundPlot rect")
          : document.querySelector(".screen img")?.naturalWidth > 0,
      )
      const seek = document.querySelector('[aria-label="Seek timeline"]')
      const seekStart = performance.now()
      const change = Object.getOwnPropertyDescriptor(
        HTMLInputElement.prototype,
        "value",
      ).set
      let maxGap = 0
      for (let n = 0; n < 12; n++) {
        const before = performance.now()
        change.call(seek, String(n / 24))
        seek.dispatchEvent(new Event("input", { bubbles: true }))
        await new Promise((resolve) => requestAnimationFrame(resolve))
        maxGap = Math.max(maxGap, performance.now() - before)
      }
      change.call(seek, "0.5")
      seek.dispatchEvent(new Event("input", { bubbles: true }))
      await wait(() =>
        document
          .querySelector(".transport strong")
          ?.textContent.includes("00.50"),
      )
      await invoke("measure", {
        sample: {
          timeline: kind,
          seek_ms: performance.now() - seekStart,
          max_gap_ms: maxGap,
        },
      })
      if (window.captureTools) {
        await new Promise((resolve) => setTimeout(resolve, 1600))
        await invoke("measure", { sample: { capture: kind } })
        await new Promise((resolve) => setTimeout(resolve, 950))
      }
      await click("Preview export")
      await wait(() => document.querySelector(".sampleDetail"))
      const sample = document.querySelector(".screen video, .screen img")
      await wait(() =>
        kind === "gif"
          ? sample.naturalWidth > 0
          : (sample.currentTime > 0.1 &&
              (kind === "audio" || sample.videoWidth > 0)) ||
            sample.error,
      )
      await invoke("measure", {
        sample: {
          playback: kind,
          time: sample.currentTime || 0,
          error: sample.error?.code || 0,
        },
      })
      if (sample.error) throw new Error("Media error " + sample.error.code)
      if (kind !== "gif") {
        await clickPause(sample)
      }
      await click("Back to source")
      await click("Export " + format)
      mediaCount++
      await wait(() =>
        document
          .querySelector(".mediaTotals")
          ?.textContent.includes(mediaCount + " completed"),
      )
    }
    passed = true
  } catch (error) {
    await invoke("measure", {
      sample: { failure: String(error).slice(0, 750) },
    })
  }
  await invoke("finish_smoke", { passed })
})()
