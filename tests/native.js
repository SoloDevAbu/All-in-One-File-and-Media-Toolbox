;(async () => {
  const invoke = window.__TAURI_INTERNALS__.invoke
  const wait = async (find, attempts = 100) => {
    for (let i = 0; i < attempts; i++) {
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
    for (const [name, ready, capture] of [
      ["Archive Manager", "Create archive", "archive"],
      ["Bulk File Renamer", "sample-001.png", "rename"],
      ["Metadata Manager", "Dimensions", "metadata"],
    ]) {
      await click(name)
      await wait(() => document.querySelector(".ft")?.innerText.includes(ready))
      if (capture === "archive") {
        await click("Extract")
        await wait(() =>
          document.querySelector(".ft")?.innerText.includes("Browse contents"),
        )
        await click("Create")
      }
      if (window.captureTools) {
        await new Promise((resolve) => setTimeout(resolve, 500))
        await invoke("measure", { sample: { capture } })
        await new Promise((resolve) => setTimeout(resolve, 950))
      }
      await click("Dashboard")
    }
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
    await click("Dashboard")
    await click("Clear all")
    await wait(() => document.body.innerText.includes("Browse files"))
    for (const [vision, title, action] of [
      ["ocr", "Text Recognition", "Recognize text"],
      ["cutout", "Background Remover", "Remove background"],
    ]) {
      await click(title)
      await invoke("pdf_fixture", { vision })
      await wait(
        () => document.querySelector(".vframe img")?.naturalWidth > 0,
        300,
      )
      const start = performance.now()
      await click(action)
      await wait(
        () =>
          vision === "ocr"
            ? document
                .querySelector(".vtext textarea")
                ?.value.toLowerCase()
                .includes("color")
            : document.querySelector(".vresult img")?.naturalWidth > 0,
        300,
      )
      await invoke("measure", {
        sample: { vision, ms: performance.now() - start },
      })
      if (window.captureTools) {
        if (vision === "ocr")
          document.querySelector(".vtext").scrollIntoView({ block: "end" })
        await new Promise((resolve) => setTimeout(resolve, 550))
        await invoke("measure", { sample: { capture: vision } })
        await new Promise((resolve) => setTimeout(resolve, 950))
      }
      await click("Dashboard")
      await click("Clear all")
      await wait(() => document.body.innerText.includes("Browse files"))
    }
    await click("Organize PDF")
    const openTime = performance.now()
    await invoke("pdf_fixture")
    await wait(() => document.querySelector(".pdfPaper img")?.naturalWidth > 0)
    const opened = performance.now() - openTime
    const rail = document.querySelector(".pdfThumbs")
    await wait(() => rail.querySelector("img")?.naturalWidth > 0)
    if (window.captureTools) {
      await new Promise((resolve) => setTimeout(resolve, 1200))
      await invoke("measure", { sample: { capture: "pdf" } })
      await new Promise((resolve) => setTimeout(resolve, 950))
    }
    const frame = () => new Promise((resolve) => requestAnimationFrame(resolve))
    let gap = 0
    for (let i = 0; i < 12; i++) {
      const start = performance.now()
      rail.scrollTop = (i % 6) * 720
      await frame()
      gap = Math.max(gap, performance.now() - start)
    }
    rail.scrollTop = 0
    await frame()
    const mounted = rail.querySelectorAll(".pdfTile").length
    if (mounted > 20) throw Error("Too many mounted PDF pages")
    const selection = performance.now()
    await click("Odd")
    await wait(() => document.body.innerText.includes("50 selected"))
    const selected = performance.now() - selection
    await click("Rotate")
    await wait(() =>
      document
        .querySelector(".pdfPaper img")
        ?.style.transform.includes("90deg"),
    )
    const moved = performance.now()
    await click("Move down")
    await wait(
      () => document.querySelector('[aria-label="Go to page"]').value === "2",
    )
    await invoke("measure", {
      sample: {
        pdf: {
          open_ms: opened,
          scroll_gap_ms: gap,
          select_ms: selected,
          reorder_ms: performance.now() - moved,
          mounted,
        },
      },
    })
    await click("Duplicate")
    await wait(() => document.body.innerText.includes("101 pages"))
    await click("Export PDF")
    await wait(() =>
      Array.from(document.querySelectorAll(".result p")).some((p) =>
        p.innerText.endsWith(".pdf"),
      ),
    )
    if (window.captureTools) {
      for (const [title, capture] of [
        ["Compress PDF", "pdf-compress"],
        ["PDF to Images", "pdf-raster"],
      ]) {
        await click("Dashboard")
        await click(title)
        await wait(
          () => document.querySelector(".pdfPaper img")?.naturalWidth > 0,
        )
        if (capture === "pdf-compress") {
          await click("Estimate savings")
          await wait(() =>
            document
              .querySelector(".pdfStudio [role=status]")
              ?.innerText.includes("%"),
          )
        }
        await new Promise((resolve) => setTimeout(resolve, 1150))
        await invoke("measure", { sample: { capture } })
        await new Promise((resolve) => setTimeout(resolve, 950))
      }
    }
    const documents = {}
    for (const [name, kind] of [
      ["Document Converter", "text"],
      ["Extract Document Text", "extract"],
      ["Presentation Converter", "slides"],
      ["Spreadsheet Converter", "sheet"],
    ]) {
      await click("Dashboard")
      await click("Clear all")
      await wait(() => document.body.innerText.includes("Browse files"))
      await click(name)
      const opened = performance.now()
      await invoke("document_fixture", { kind })
      await wait(() => document.querySelector(".docRow"))
      documents[kind] = performance.now() - opened
      if (window.captureTools) {
        await new Promise((resolve) => setTimeout(resolve, 600))
        await invoke("measure", { sample: { capture: "doc-" + kind } })
        await new Promise((resolve) => setTimeout(resolve, 950))
      }
      if (kind === "sheet") {
        await wait(
          () =>
            document.querySelector('[title="Next results"]')?.disabled ===
            false,
        )
        document.querySelector('[title="Next results"]').click()
        await wait(
          () => document.querySelector(".docRow span")?.textContent === "81",
        )
        await click("Export TSV")
        await wait(() =>
          Array.from(document.querySelectorAll(".result p")).some((p) =>
            p.innerText.endsWith(".tsv"),
          ),
        )
      }
    }
    await invoke("measure", { sample: { documents } })
    const automationShot = async (name) => {
      if (!window.captureTools) return
      await new Promise((resolve) => setTimeout(resolve, 600))
      await invoke("measure", { sample: { capture: name } })
      await new Promise((resolve) => setTimeout(resolve, 950))
    }
    await click("Clear finished")
    await click("Dashboard")
    await click("Clear all")
    await click("Browse files")
    await wait(() => document.body.innerText.includes("sample.png"))
    await click("Batch Processing")
    await wait(() => document.querySelector(".flowCheck"))
    await automationShot("batch")
    await click("Presets")
    await wait(() => document.querySelector(".presetGrid article"))
    await automationShot("presets")
    const web = await wait(() =>
      [...document.querySelectorAll(".presetGrid article")].find((a) =>
        a.innerText.includes("Web-optimized images"),
      ),
    )
    web.querySelector("button.link").click()
    await wait(() => document.querySelectorAll(".flowLine li").length === 2)
    await automationShot("workflow")
    await click("Run batch")
    await wait(
      () => document.querySelector(".result p")?.textContent.endsWith(".webp"),
      400,
    )
    await click("Processing History")
    await wait(() =>
      document.querySelector(".flowHistory")?.innerText.includes(".webp"),
    )
    await automationShot("history")
    if (window.measureRecovery) {
      await click("Processing Queue")
      await click("Clear finished")
      await click("Dashboard")
      await click("Clear all")
      await wait(() => document.body.innerText.includes("Browse files"))
      await invoke("measure", { sample: { recovering: true } })
      await new Promise((resolve) => setTimeout(resolve, 3500))
    }
    passed = true
  } catch (error) {
    await invoke("measure", {
      sample: { failure: String(error).slice(0, 750) },
    })
  }
  await invoke("finish_smoke", { passed })
})()
