import { useEffect, useState } from "react"
import { preview } from "./previews"
import {
  File,
  FolderOpen,
  Plus,
  Upload,
  Sun,
  Moon,
  Monitor,
} from "lucide-react"
import { Button } from "@/components/ui/button"
import { desktop, displayPath, type Info, type Settings, themes } from "./model"

// A draft can stay mounted behind global search. Its window listeners must
// never process shortcuts meant for the shell or a search result.
export function workspaceKey(event: KeyboardEvent) {
  if (event.isComposing || event.defaultPrevented) return false
  const target = event.target
  if (!(target instanceof Element) || target === document.body)
    return !document.querySelector(".searchResults")
  return !target.closest("header, aside, .searchResults, .content[hidden]")
}

export function DropZone({
  pick,
  compact,
  hint,
}: {
  pick: (folder: boolean) => void
  compact: boolean
  hint?: string
}) {
  return (
    <div className={"drop " + (compact ? "compact" : "")}>
      <div className="dropCopy">
        {compact && (
          <span className="uploadMark">
            <Upload />
          </span>
        )}
        <h2>Drop files here</h2>
        <p>{hint ?? "Select files or a folder from your device."}</p>
        <div className="actions">
          <Button onClick={() => pick(false)}>
            <Plus />
            Browse files
          </Button>
          <button className="secondary" onClick={() => pick(true)}>
            <FolderOpen />
            Add folder
          </button>
        </div>
      </div>
    </div>
  )
}

export function Thumbnail({
  file,
  media = false,
}: {
  file: Info
  media?: boolean
}) {
  const [image, setImage] = useState("")
  useEffect(() => {
    if (!desktop || (!media && (!file.image || file.size > 64 * 1024 * 1024)))
      return
    setImage("")
    return preview(file, setImage)
  }, [file, media])
  return image ? <img src={image} alt={file.name} /> : <File />
}
export type DestinationProps = {
  directory: string | null
  choose: (reset: boolean) => void
}
export function Destination({ directory, choose }: DestinationProps) {
  return (
    <div className="row">
      <div className="grow">
        <strong>Output folder</strong>
        <small title={directory ?? ""}>
          {directory ? displayPath(directory) : "Same folder as each input"}
        </small>
      </div>
      {directory && (
        <button className="link" onClick={() => choose(true)}>
          Reset
        </button>
      )}
      <button
        className="secondary"
        disabled={!desktop}
        onClick={() => choose(false)}
      >
        <FolderOpen /> Choose
      </button>
    </div>
  )
}
export function Preferences({
  settings,
  change,
  ...props
}: DestinationProps & { settings: Settings; change: (s: Settings) => void }) {
  return (
    <section className="panel settings">
      <h2>General</h2>
      <div className="row">
        <strong>Theme</strong>
        <div className="segments push">
          {themes.map((t) => {
            const Icon = { Light: Sun, Dark: Moon, System: Monitor }[t]
            return (
              <button
                key={t}
                aria-pressed={settings.theme === t}
                onClick={() => change({ ...settings, theme: t })}
              >
                <Icon />
                {t}
              </button>
            )
          })}
        </div>
      </div>
      <Destination {...props} />
      <label className="row">
        <div className="grow">
          <strong>Filename suffix</strong>
          <small>Up to 32 letters, numbers, hyphens or underscores</small>
        </div>
        <input
          maxLength={32}
          aria-label="Filename suffix"
          placeholder="No suffix"
          value={settings.suffix}
          onChange={(e) =>
            change({
              ...settings,
              suffix: e.target.value.replace(/[^\w-]/g, ""),
            })
          }
        />
      </label>
      <label className="row">
        <strong>Maximum concurrent jobs</strong>
        <select
          className="push"
          value={settings.limit}
          onChange={(e) =>
            change({ ...settings, limit: Number(e.target.value) })
          }
        >
          {[1, 2, 3, 4].map((n) => (
            <option key={n}>{n}</option>
          ))}
        </select>
      </label>
      <label className="row">
        <div className="grow">
          <strong>Overwrite existing outputs</strong>
          <small>
            Replace matching output files. Selected originals stay protected.
          </small>
        </div>
        <input
          type="checkbox"
          checked={settings.overwrite}
          onChange={(e) => change({ ...settings, overwrite: e.target.checked })}
        />
      </label>
      {!desktop && <p>Output folder selection requires the desktop app.</p>}
    </section>
  )
}
