import { useEffect, useState, useRef, useMemo } from "react"
import { useVirtualizer } from "@tanstack/react-virtual"
import { preview } from "./previews"
import {
  File,
  FolderOpen,
  Image,
  Music,
  Plus,
  Upload,
  Video,
  X,
} from "lucide-react"
import { Button } from "@/components/ui/button"
import {
  desktop,
  size,
  displayPath,
  type Info,
  type Settings,
  themes,
} from "./model"

export function DropZone({
  pick,
  compact,
}: {
  pick: (folder: boolean) => void
  compact: boolean
}) {
  return (
    <div className={"drop " + (compact ? "compact" : "")}>
      <div>
        <h2>Drop files here</h2>
        <p>Choose one or more files to get started.</p>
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
      {!compact && (
        <div className="illustration" aria-hidden>
          <i className="orbit" />
          <i className="orbit second" />
          <i className="star">✦</i>
          <i className="star two">✦</i>
          <i className="star three">✦</i>
          <div className="folder">
            <div className="paper song">
              <Music />
            </div>
            <div className="paper movie">
              <Video />
            </div>
            <div className="paper photo">
              <Image />
            </div>
            <div className="front">
              <Upload />
            </div>
          </div>
        </div>
      )}
    </div>
  )
}

function Thumbnail({ file }: { file: Info }) {
  const [image, setImage] = useState("")
  useEffect(() => {
    if (
      !desktop ||
      !file.image ||
      !file.dimensions ||
      file.size > 64 * 1024 * 1024
    )
      return
    setImage("")
    return preview(file, setImage)
  }, [file])
  return image ? <img src={image} alt={file.name} /> : <File />
}
export function FilesPanel({
  files,
  toggle,
  remove,
  pick,
}: {
  files: (Info & { selected: boolean })[]
  toggle: (path?: string) => void
  remove: (path?: string) => void
  pick: (folder: boolean) => void
}) {
  const selected = useMemo(() => files.filter((f) => f.selected), [files])
  const scroll = useRef<HTMLDivElement>(null)
  const rows = useVirtualizer({
    count: files.length,
    getScrollElement: () => scroll.current,
    estimateSize: () => 68,
    overscan: 4,
  })
  return (
    <section className="panel">
      <div className="row fileHead">
        <input
          aria-label="Select all"
          type="checkbox"
          checked={files.length === selected.length}
          onChange={() => toggle()}
        />
        <strong>
          {selected.length} of {files.length} selected
        </strong>
        <button className="link push" onClick={() => pick(false)}>
          Add files
        </button>
        <button title="Add folder" onClick={() => pick(true)}>
          <FolderOpen />
        </button>
        <button className="link" onClick={() => remove()}>
          Clear all
        </button>
      </div>
      <div className="fileList" ref={scroll}>
        <div style={{ height: rows.getTotalSize(), position: "relative" }}>
          {rows.getVirtualItems().map((row) => {
            const f = files[row.index]
            return (
              <div
                className="row file"
                key={f.path}
                style={{
                  position: "absolute",
                  width: "100%",
                  height: row.size,
                  top: 0,
                  transform: "translateY(" + row.start + "px)",
                }}
              >
                <input
                  type="checkbox"
                  aria-label={"Select " + f.name}
                  checked={f.selected}
                  onChange={() => toggle(f.path)}
                />
                <div className="thumb">
                  <Thumbnail file={f} />
                </div>
                <div className="grow">
                  <strong title={displayPath(f.path)}>{f.name}</strong>
                  <small>
                    {f.format} · {size(f.size)}{" "}
                    {f.dimensions && " · " + f.dimensions.join(" × ")}{" "}
                    {f.modified != null &&
                      " · " + new Date(f.modified * 1000).toLocaleDateString()}
                  </small>
                </div>
                <button
                  title={"Remove " + f.name}
                  onClick={() => remove(f.path)}
                >
                  <X />
                </button>
              </div>
            )
          })}
        </div>
      </div>
    </section>
  )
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
    <div className="panel settings">
      <div className="row">
        <strong>Theme</strong>
        <div className="segments push">
          {themes.map((t) => (
            <button
              key={t}
              aria-pressed={settings.theme === t}
              onClick={() => change({ ...settings, theme: t })}
            >
              {t}
            </button>
          ))}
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
    </div>
  )
}
