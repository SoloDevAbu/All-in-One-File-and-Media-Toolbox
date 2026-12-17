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
          document.querySelector(".imageTotals")?.textContent.includes(images + " completed") &&
          !document.querySelector("aside b,[data-failed=true]"),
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
