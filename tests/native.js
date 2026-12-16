(async () => {
  const wait = () => new Promise(resolve => setTimeout(resolve, 50))
  const button = () => document.querySelector("button")
  let passed = false
  for (let i = 0; i < 100 && !button(); i++) await wait()
  if (button()?.textContent.trim() === "Run setup check") {
    button().click()
    for (let i = 0; i < 100; i++) {
      if (document.querySelector('[role="status"]')?.textContent === "Desktop check passed") {
        passed = true
        break
      }
      await wait()
    }
  }
  await window.__TAURI_INTERNALS__.invoke("finish_smoke", { passed })
})()
