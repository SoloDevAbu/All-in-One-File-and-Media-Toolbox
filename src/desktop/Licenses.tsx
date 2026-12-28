import { invoke } from "@tauri-apps/api/core"
import { useEffect, useState } from "react"

function Reader() {
  const [files, setFiles] = useState<string[]>([])
  const [name, select] = useState("")
  const [text, show] = useState("")
  const [error, fail] = useState("")

  useEffect(() => {
    let current = true
    invoke<string[]>("license_files")
      .then((names) => current && setFiles(names))
      .catch(() => current && fail("Cannot list the installed notices."))
    return () => { current = false }
  }, [])
  useEffect(() => {
    if (!name) return
    let current = true
    invoke<string>("license_text", { name })
      .then((value) => current && show(value))
      .catch(() => current && fail("Cannot read this notice."))
    return () => { current = false }
  }, [name])

  return <>
    <label>
      Notice file
      <select value={name} disabled={!files.length} style={{ maxWidth: "100%" }}
        onChange={(e) => {
          show("")
          fail("")
          select(e.target.value)
        }}>
        <option value="">Select a notice</option>
        {files.map((file) => <option key={file}>{file}</option>)}
      </select>
    </label>
    {error && <p role="alert">{error}</p>}
    {text && <pre tabIndex={0} aria-label={name} style={{
      maxHeight: "45vh", overflow: "auto", whiteSpace: "pre-wrap", overflowWrap: "anywhere",
    }}>{text}</pre>}
  </>
}

export default function Licenses() {
  const [open, expand] = useState(false)
  return <section className="panel deskSettings" aria-label="Third-party licenses">
    <button aria-expanded={open} onClick={() => expand(!open)}>Third-party licenses</button>
    {open && <>
      <p>This software uses FFmpeg under the GNU LGPL 2.1 or later. You may replace compatible shared libraries and reverse engineer for debugging those modifications. See BUILD.txt for configuration and FFmpeg-LGPL.txt for terms.</p>
      <Reader />
    </>}
  </section>
}
