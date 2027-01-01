import SaveSettings from "../batch/SaveSettings"
import { useEffect, useState, useReducer, useRef, useMemo } from "react"
import { useVirtualizer } from "@tanstack/react-virtual"
import { invoke } from "@tauri-apps/api/core"
import {
  Undo2,
  Redo2,
  RotateCcw,
  FilePlus2,
  FolderPlus,
  X,
  ArrowRight,
  SlidersHorizontal,
  Scaling,
  Crop,
  FolderOutput,
} from "lucide-react"
import { Button } from "@/components/ui/button"
import {
  Destination,
  Thumbnail,
  workspaceKey,
  DropZone,
  type DestinationProps,
} from "../Workspace"
import { desktop, size, type Info, type Settings } from "../model"
import { Canvas } from "./Canvas"
import { Encoding, Sizing, Transform } from "./Inspector"
import {
  initial,
  change,
  cropCenter,
  savings,
  type ImageTool,
  type Preview,
  type Recipe,
} from "./recipe"
import "./editor.css"

type Input = Info & { selected: boolean }
type Props = DestinationProps & {
  tool: ImageTool
  files: Input[]
  selected: number
  busy: boolean
  pick: (folder: boolean, recursive?: boolean) => void
  toggle: (path?: string) => void
  remove: (path?: string) => void
  submit: (edit: Recipe) => void
  settings: Settings
}
type Tab = "Format" | "Resize" | "Transform" | "Output"
type Mode = "crop" | "result" | "compare"
const actions = {
  compress: "Compress images",
  convert: "Convert images",
  resize: "Resize images",
  crop: "Export images",
}
const tabs = {
  Format: SlidersHorizontal,
  Resize: Scaling,
  Transform: Crop,
  Output: FolderOutput,
}
export function Strip({
  files,
  selected,
  toggle,
  pick,
  remove,
  focus,
  onFocus,
  media = false,
}: Pick<Props, "files" | "selected" | "toggle" | "pick" | "remove"> & {
  media?: boolean
  focus: string
  onFocus: (path: string) => void
}) {
  const ref = useRef<HTMLDivElement>(null)
  const rows = useVirtualizer({
    count: files.length,
    getScrollElement: () => ref.current,
    horizontal: true,
    estimateSize: () => 148,
    overscan: 4,
  })
  return (
    <div className="strip">
      <div className="row">
        <input
          type="checkbox"
          aria-label="Select all"
          ref={(input) => {
            if (input)
              input.indeterminate = selected > 0 && selected < files.length
          }}
          onChange={() => toggle()}
          checked={files.length === selected}
        />
        <strong>
          {selected} of {files.length} selected
        </strong>
        <button
          className="link push"
          onClick={() => pick(false)}
          title="Add files"
        >
          <FilePlus2 />
          Add
        </button>
        <button
          className="link"
          onClick={() => pick(true, true)}
          title="Add folder with subfolders"
        >
          <FolderPlus />
          Folder
        </button>
        <button className="link" onClick={() => remove()}>
          Clear all
        </button>
      </div>
      <div className="film" ref={ref}>
        <div
          style={{
            width: rows.getTotalSize(),
            height: 62,
            position: "relative",
          }}
        >
          {rows.getVirtualItems().map((row) => {
            const f = files[row.index]
            return (
              <div
                key={f.path}
                className={"filmItem" + (focus === f.path ? " current" : "")}
                style={{ left: row.start }}
              >
                <input
                  type="checkbox"
                  checked={f.selected}
                  aria-label={"Select " + f.name}
                  onChange={() => toggle(f.path)}
                />
                <button
                  aria-pressed={focus === f.path}
                  title={"Preview " + f.name}
                  onClick={() => onFocus(f.path)}
                >
                  <div className="thumb">
                    <Thumbnail file={f} media={media} />
                  </div>
                  <span>{f.name}</span>
                </button>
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
    </div>
  )
}

type Measured = { bytes: number; summary: string }
function usePreview(file: Input | undefined, edit: Recipe) {
  const [view, setView] = useState<Preview>()
  const [measurement, setMeasurement] = useState<Measured>()
  const [error, setError] = useState("")
  const [waiting, setWaiting] = useState(false)
  const [measuring, setMeasuring] = useState(false)
  const sequence = useRef(0)
  const path = file?.path
  const local = file?.local
  useEffect(() => {
    setView(undefined)
    if (
      desktop ||
      !local ||
      !local.type.startsWith("image/") ||
      local.size > 64 * 1024 * 1024
    )
      return
    const url = URL.createObjectURL(local)
    const img = new Image()
    img.onload = () => {
      const original: [number, number] = [img.width, img.height]
      setView({ before: url, after: url, original, result: original })
    }
    img.onerror = () => setError("This browser cannot display this file.")
    img.src = url
    return () => {
      img.onload = null
      img.onerror = null
      URL.revokeObjectURL(url)
    }
  }, [path, local])
  useEffect(() => {
    const id = ++sequence.current
    setMeasurement(undefined)
    setError("")
    setMeasuring(false)
    if (!desktop || !path) return
    setWaiting(true)
    const timer = setTimeout(() => {
      invoke<Preview>("image_preview", { path, edit, measure: false })
        .then((value) => {
          if (id === sequence.current) setView(value)
        })
        .catch((e) => {
          if (id === sequence.current) setError(String(e))
        })
        .finally(() => {
          if (id === sequence.current) setWaiting(false)
        })
    }, 180)
    return () => {
      clearTimeout(timer)
      sequence.current++
      void invoke("stop_preview", { clear: false }).catch(() => {})
    }
  }, [path, edit])
  useEffect(
    () => () => {
      if (desktop) void invoke("stop_preview", { clear: true }).catch(() => {})
    },
    [],
  )
  async function measure() {
    const id = ++sequence.current
    setMeasuring(true)
    setError("")
    try {
      const value = await invoke<Measured>("image_preview", {
        path,
        edit,
        measure: true,
      })
      if (id === sequence.current) setMeasurement(value)
    } catch (e) {
      if (id === sequence.current) setError(String(e))
    } finally {
      if (id === sequence.current) setMeasuring(false)
    }
  }
  return { view, waiting, measurement, error, measure, measuring }
}

export default function Editor({
  tool,
  files,
  selected,
  busy,
  pick,
  toggle,
  remove,
  settings,
  directory,
  choose,
  submit,
}: Props) {
  const [tab, setTab] = useState<Tab>(
    tool === "crop" ? "Transform" : tool === "resize" ? "Resize" : "Format",
  )
  const [mode, setMode] = useState<Mode>(
    tool === "compress" ? "compare" : "result",
  )
  const [focused, focus] = useState("")
  const [ratio, setRatio] = useState(0)
  const [history, update] = useReducer(change, {
    past: [],
    present: initial(tool),
    future: [],
  })
  const edit = history.present
  const file = useMemo(
    () => files.find((f) => f.path === focused) ?? files[0],
    [files, focused],
  )
  const { view, measurement, measure, error, waiting, measuring } = usePreview(
    file,
    edit,
  )
  const autoCrop = useRef(tool === "crop")
  useEffect(() => {
    if (autoCrop.current && view) {
      autoCrop.current = false
      update({ crop: cropCenter(view.original, 0) })
      setMode("crop")
    }
  }, [view])
  const ready = desktop && !busy && selected > 0
  const exportAll = () => {
    if (ready) submit(edit)
  }
  useEffect(() => {
    function key(e: KeyboardEvent) {
      if (!workspaceKey(e)) return
      if (!(e.ctrlKey || e.metaKey)) return
      if (e.key === "Enter") {
        e.preventDefault()
        exportAll()
        return
      }
      if ((e.target as HTMLElement)?.matches("input,textarea,select")) return
      if (e.key.toLowerCase() === "z") {
        e.preventDefault()
        update(e.shiftKey ? "redo" : "undo")
      }
      if (e.key.toLowerCase() === "y") {
        e.preventDefault()
        update("redo")
      }
    }
    window.addEventListener("keydown", key)
    return () => window.removeEventListener("keydown", key)
  })
  const delta =
    measurement && file ? savings(file.size, measurement.bytes) : null
  return (
    <div className="studio">
      <div className="desk">
        {file ? (
          <div className="studioCard">
            <div className="row sourceLine">
              <div className="grow">
                <strong title={file.name}>{file.name}</strong>
                <small>
                  {file.format} · {size(file.size)}{" "}
                  {view && " · " + view.original.join(" × ")}
                </small>
              </div>
              <button
                title="Undo (Ctrl/⌘ Z)"
                disabled={!history.past.length}
                onClick={() => update("undo")}
              >
                <Undo2 />
              </button>
              <button
                title="Redo (Ctrl/⌘ Shift Z)"
                disabled={!history.future.length}
                onClick={() => update("redo")}
              >
                <Redo2 />
              </button>
              <button
                className="link"
                title="Reset adjustments"
                onClick={() => {
                  update(initial(tool))
                  setMode("result")
                  setRatio(0)
                }}
              >
                <RotateCcw />
                Reset
              </button>
            </div>
            {view ? (
              <Canvas
                key={file.path}
                view={view}
                crop={edit.crop}
                commit={(crop) => update({ crop })}
                ratio={ratio}
                mode={mode === "crop" && !edit.crop ? "result" : mode}
                setMode={setMode}
                busy={waiting}
              />
            ) : (
              <div className="stage">
                <p>
                  {waiting
                    ? "Preparing preview…"
                    : "No image preview available"}
                </p>
              </div>
            )}
            {error && (
              <p role="alert" className="imageError">
                {error}
              </p>
            )}
            <div className="row measure">
              <div className="grow">
                <strong>
                  {desktop
                    ? edit.format.toUpperCase() +
                      (view ? " · " + view.result.join(" × ") + " px" : "")
                    : "Original only"}
                </strong>
                <small>
                  {measurement && delta
                    ? size(file.size) +
                      " → " +
                      size(measurement.bytes) +
                      " · " +
                      size(Math.abs(delta.difference)) +
                      " (" +
                      delta.percent.toFixed(1) +
                      "%) " +
                      (delta.difference >= 0 ? "saved" : "larger")
                    : desktop
                      ? "Scaled preview · Measure for exact size"
                      : "Use the desktop app for editing and export."}
                </small>
              </div>
              {desktop && (
                <button
                  className="secondary"
                  disabled={waiting || measuring}
                  onClick={() => void measure()}
                >
                  {measuring ? "Encoding…" : "Measure size"}
                </button>
              )}
            </div>
          </div>
        ) : (
          <>
            <DropZone pick={(folder) => pick(folder, true)} compact />
            <div className="formatNote">
              <strong>One image or an entire folder</strong>
              <p>
                JPG, PNG, WebP, AVIF, BMP, TIFF, ICO and static SVG. Up to 64
                MiB and 36 MP per image. Folders include subfolders.
              </p>
              <p>
                All adjustments stay local. Originals are unchanged until you
                export a separate copy.
              </p>
            </div>
          </>
        )}
        {file && (
          <Strip
            files={files}
            selected={selected}
            toggle={toggle}
            pick={pick}
            remove={remove}
            focus={file.path}
            onFocus={focus}
          />
        )}
      </div>
      <section className="inspector">
        <div className="inspectorTabs">
          {(Object.keys(tabs) as Tab[]).map((name) => {
            const Icon = tabs[name]
            return (
              <button
                key={name}
                aria-pressed={tab === name}
                onClick={() => {
                  setTab(name)
                  if (name !== "Transform" && mode === "crop") setMode("result")
                }}
              >
                <Icon />
                {name}
              </button>
            )
          })}
        </div>
        <div className="inspectorBody" key={tab}>
          {tab === "Format" ? (
            <Encoding edit={edit} update={update} />
          ) : tab === "Resize" ? (
            <Sizing edit={edit} update={update} />
          ) : tab === "Transform" ? (
            <Transform
              edit={edit}
              update={update}
              dimensions={view?.original}
              ratio={ratio}
              setRatio={setRatio}
              onCrop={() => setMode("crop")}
              onResult={() => setMode("result")}
            />
          ) : (
            <>
              <Destination directory={directory} choose={choose} />
              <SaveSettings operation={{ tool: "image", edit: edit }} />
              <label>
                Filename pattern
                <input
                  value={edit.pattern}
                  maxLength={96}
                  onChange={(e) => update({ pattern: e.target.value })}
                />
              </label>
              <div className="tokens">
                {["{name}", "{suffix}", "{format}", "{n}"].map((t) => (
                  <button
                    key={t}
                    onClick={() => update({ pattern: edit.pattern + t })}
                  >
                    {t}
                  </button>
                ))}
              </div>
              <small>
                Suffix is “{settings.suffix}”. The extension is added
                automatically.
              </small>
              <label className="check">
                <input
                  type="checkbox"
                  checked={edit.keepFolders}
                  onChange={(e) => update({ keepFolders: e.target.checked })}
                />
                Preserve subfolders
              </label>
              <small>
                Folder structure is recreated under the selected output folder.
                Without a destination, exports stay beside their sources.
              </small>
              <small>
                8-bit static output only. Animations and multiple pages are
                rejected.
              </small>
            </>
          )}
        </div>
        <div className="exportAction">
          <button className="link" onClick={() => setTab("Output")}>
            <FolderOutput />
            <span>{directory ?? "Same folder as each input"}</span>
          </button>
          <small>
            {selected > 1
              ? "These edits apply to all selected files."
              : settings.overwrite
                ? "Single exports can replace existing outputs."
                : "Keep both on name conflicts."}
          </small>
          <Button
            title="Export (Ctrl/⌘ Enter)"
            disabled={!ready}
            onClick={exportAll}
          >
            {actions[tool]} {selected > 1 && "(" + selected + ")"}
            <ArrowRight />
          </Button>
          {!desktop && <small>Processing requires the desktop app.</small>}
        </div>
      </section>
    </div>
  )
}
