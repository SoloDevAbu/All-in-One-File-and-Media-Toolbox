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
  let passed = false
  try {
    await click("Browse files")
    await wait(() => document.body.innerText.includes("sample.png"))
    await click("Image Converter")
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
      document.querySelector(".result dl")?.textContent.includes("12 × 12"),
    )
    passed = true
  } catch (error) {
    console.error(error)
  }
  await invoke("finish_smoke", { passed })
})()
