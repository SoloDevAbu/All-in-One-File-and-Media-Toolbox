import { Bookmark } from "lucide-react"
import { useState } from "react"
import type { Options } from "../model"

// Loaded with the individual studio. No library reads until a save is requested.
export default function SaveSettings({
  operation,
}: {
  operation: Options["operation"]
}) {
  const [open, expand] = useState(false),
    [name, rename] = useState(""),
    [note, say] = useState("")
  async function save() {
    const { fromTool, save } = await import("./store")
    const plan = fromTool({
      operation,
      suffix: "-processed",
      directory: null,
      overwrite: false,
      report: false,
    })
    if (!plan)
      throw Error(
        "These settings are specific to the current file. Create a portable recipe in Workflow Builder.",
      )
    await save({
      id: crypto.randomUUID(),
      name: name.trim(),
      plan,
      recent: 0,
      favorite: false,
    })
    say("Saved to Preset Library")
    expand(false)
  }
  return (
    <div className="toolPreset">
      <button
        type="button"
        className="link"
        aria-expanded={open}
        onClick={() => {
          say("")
          expand(!open)
        }}
      >
        <Bookmark /> Save tool preset
      </button>
      {open && (
        <>
          <small>
            Only portable processing settings are saved. Reselect files and
            review output naming in the builder. Private edits, passwords,
            watermark text and paths stay out.
          </small>
          <div className="row">
            <input
              className="grow"
              aria-label="New preset name"
              value={name}
              placeholder="Preset name"
              onChange={(e) => rename(e.target.value)}
            />
            <button
              type="button"
              className="link"
              disabled={!name.trim()}
              onClick={() => void save().catch((e) => say(String(e)))}
            >
              Save
            </button>
          </div>
        </>
      )}
      {note && <small role="status">{note}</small>}
    </div>
  )
}
