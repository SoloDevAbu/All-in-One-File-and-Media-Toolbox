import SaveSettings from "../batch/SaveSettings"
import { useEffect, useMemo, useReducer, useState, useRef } from "react"
import { invoke } from "@tauri-apps/api/core"
import {
  ArrowRight,
  Undo2,
  Redo2,
  RotateCcw,
  SlidersHorizontal,
} from "lucide-react"
import { Button } from "@/components/ui/button"
import { desktop, size } from "../model"
import { Strip } from "../images/Editor"
import {
  Thumbnail,
  workspaceKey,
  DropZone,
  Destination,
  type DestinationProps,
} from "../Workspace"
import { tools } from "../catalog"
import {
  defaults,
  blank,
  move,
  revise,
  initial,
  change,
  generate,
  type Details,
  type Page,
  type Source,
  type Edit,
} from "./plan"
import { Viewer, view } from "./Viewer"
import { Controls, Actions, Estimate } from "./Controls"
import "./studio.css"

type Props = DestinationProps & {
  openOCR: () => void
  id: string
  files: Source[]
  busy: boolean
  pick: (folder: boolean, recursive?: boolean) => void
  toggle: (p?: string) => void
  remove: (p?: string) => void
  submit: (paths: string[], edit: Edit) => void
}
const empty: Details[] = []
function useDocuments(files: Source[], password: string) {
  const [result, set] = useState<{
    files: Source[]
    details: Details[]
    error?: string
  }>()
  useEffect(() => {
    if (!desktop || !files.length) return
    let live = true
    async function inspect() {
      const details: Details[] = []
      let total = 0
      for (const f of files) {
        const info = await view<Details>(f.path, password, { kind: "info" })
        if (!live) return
        total += info.pages
        if (total > 10000)
          throw Error("Select at most 10,000 pages for one output.")
        details.push(info)
      }
      set({ files, details })
    }
    set(undefined)
    void inspect().catch((e) => {
      if (live) set({ files, details: empty, error: String(e) })
    })
    return () => {
      live = false
      void invoke("pdf_clear")
    }
  }, [files, password])
  return result?.files === files ? result : undefined
}
export default function Studio({
  openOCR,
  id,
  files,
  toggle,
  remove,
  pick,
  busy,
  submit,
  ...destination
}: Props) {
  const mode = id.slice(3).toLowerCase()
  const photosOnly = mode === "images",
    arrange = mode === "organize" || mode === "merge",
    combine = arrange || photosOnly
  const [focus, show] = useState("")
  const [input, enter] = useState(""),
    [password, open] = useState(""),
    [newPassword, protect] = useState("")
  const [h, update] = useReducer(change, mode, (m) => initial(defaults(m)))
  const e = h.current
  const photos = useMemo(
    () =>
      files.filter((f) => f.selected && /\.(jpe?g|png|webp)$/i.test(f.name)),
    [files],
  )
  const chosen = useMemo(
    () =>
      photosOnly
        ? photos
        : files.filter((f) => f.selected && /\.pdf$/i.test(f.name)),
    [files, photos, photosOnly],
  )
  const file = chosen.find((f) => f.path === focus) ?? chosen[0]
  const sources = useMemo(
    () =>
      photosOnly || chosen.length === 0 || (arrange && chosen.length > 128)
        ? []
        : arrange
          ? chosen
          : [file],
    [chosen, arrange, file, photosOnly],
  )
  const result = useDocuments(sources, password)
  const details = result?.details ?? empty
  const base = useMemo(() => generate(details), [details])
  const [position, go] = useState(0),
    [selected, choose] = useState(new Set([0]))
  const previous = useRef<Source[]>([])
  const info = details.find((_, i) => sources[i] === file) ?? details[0]
  const pages = arrange && e.pages.length ? e.pages : base
  const index = Math.min(position, Math.max(0, pages.length - 1))
  const ready = !!details.length && previous.current === sources
  function select(n: number, add = false, range = false) {
    go(n)
    if (range)
      choose(
        new Set(
          Array.from(
            { length: Math.abs(n - index) + 1 },
            (_, i) => Math.min(index, n) + i,
          ),
        ),
      )
    else if (add) {
      const next = new Set(selected)
      if (!next.delete(n)) next.add(n)
      choose(next)
    } else choose(new Set([n]))
  }
  useEffect(() => {
    if (!details.length) return
    const old = previous.current
    previous.current = sources
    select(0)
    if (arrange && old.length) {
      const append = old.every((f, i) => sources[i]?.path === f.path)
      const next =
        append && e.pages.length
          ? [...e.pages, ...base.filter((p) => p.file >= old.length)]
          : []
      update({ load: { ...e, pages: next.length <= 10000 ? next : [] } })
    } else update({ load: e })
  }, [sources, details])
  const [acknowledged, ack] = useState(false),
    [plain, allow] = useState(false)
  useEffect(() => {
    ack(false)
    allow(false)
  }, [chosen, password])
  function reorder(from: number, to: number) {
    if (from !== to) {
      update({ pages: move(pages, from, to) })
      select(to)
    }
  }
  function action(name: string) {
    let next: Page[]
    if (name === "Blank") {
      next = pages.slice()
      next.splice(index + 1, 0, blank())
    } else next = revise(pages, selected, name)
    if (next.length && next.length <= 10000) {
      update({ pages: next })
      if (name !== "Rotate")
        select(
          Math.min(
            next.length - 1,
            name === "Reverse"
              ? pages.length - 1 - index
              : index + Number(name === "Blank"),
          ),
        )
    }
  }
  function undo(kind: "undo" | "redo" | "reset") {
    update(kind)
    select(0)
    if (kind === "reset") {
      protect("")
      ack(false)
      allow(false)
    }
  }
  useEffect(() => {
    function shortcut(ev: KeyboardEvent) {
      if (!workspaceKey(ev)) return
      if ((ev.target as Element)?.closest("input,select,textarea")) return
      const mod = ev.ctrlKey || ev.metaKey
      const k = ev.key.toLowerCase()
      if (mod && (k === "z" || k === "y"))
        undo(ev.shiftKey || k === "y" ? "redo" : "undo")
      else if (!ready) return
      else if (mod && k === "a") choose(new Set(pages.map((_, i) => i)))
      else if (k === "arrowright" || k === "arrowdown")
        select(Math.min(pages.length - 1, index + 1))
      else if (k === "arrowleft" || k === "arrowup")
        select(Math.max(0, index - 1))
      else if (arrange && k === "delete") action("Delete")
      else return
      ev.preventDefault()
    }
    window.addEventListener("keydown", shortcut)
    return () => window.removeEventListener("keydown", shortcut)
  })
  const recipe = useMemo<Edit>(
    () => ({
      ...e,
      password,
      newPassword,
      acknowledge: acknowledged,
      allowPlain: plain,
      extra: combine ? chosen.slice(1).map((f) => f.path) : [],
    }),
    [e, password, newPassword, acknowledged, plain, combine, chosen],
  )
  const signed =
    details.some((i) => i.signed) &&
    !["text", "info", "raster", "embedded"].includes(mode)
  const locked =
    details.some((i) => i.encrypted) && !["unlock", "protect"].includes(mode)
  const ok =
    desktop &&
    !busy &&
    file &&
    (photosOnly || ready) &&
    (!combine || chosen.length <= 128) &&
    (!signed || acknowledged) &&
    (!locked || plain) &&
    (mode !== "protect" || Array.from(newPassword).length >= 8) &&
    (mode !== "merge" || chosen.length > 1) &&
    (mode !== "unlock" || !!password) &&
    (mode !== "stamp" ||
      e.text ||
      e.header ||
      e.footer ||
      e.numbers ||
      photos.some((f) => f.path === e.logo)) &&
    (mode !== "crop" || e.crop.some(Boolean))
  const tool = tools.find((t) => t.id === id)!
  return (
    <section className="studio pdfStudio">
      <div className="desk">
        {!files.length ? (
          <DropZone
            compact
            pick={pick}
            hint={
              photosOnly
                ? "Choose JPG, WebP or PNG images."
                : combine
                  ? "Choose up to 128 PDF documents."
                  : "Choose a PDF document to get started."
            }
          />
        ) : !file ? (
          <div className="studioCard pdfEmpty">
            Select {photosOnly ? "a JPG, WebP or PNG image" : "a PDF document"}{" "}
            to begin.
          </div>
        ) : photosOnly ? (
          <div className="studioCard pdfEmpty">
            <Thumbnail file={file} />
            <small>
              {file.name} · {size(file.size)}
            </small>
          </div>
        ) : ready ? (
          <Viewer
            files={sources}
            password={password}
            pages={pages}
            details={details}
            index={index}
            selected={selected}
            select={select}
            reorder={arrange ? reorder : undefined}
          />
        ) : (
          <div className="studioCard pdfEmpty">
            {!desktop
              ? "Open a PDF in the desktop app to preview pages."
              : (result?.error ??
                (sources.length
                  ? "Opening document…"
                  : "Select up to 128 documents."))}
          </div>
        )}
        {files.length > 0 && (
          <Strip
            files={files}
            selected={files.filter((f) => f.selected).length}
            toggle={toggle}
            remove={remove}
            pick={pick}
            focus={
              arrange && ready
                ? sources[pages[index].file].path
                : (file?.path ?? "")
            }
            onFocus={(path) => {
              if (!files.find((f) => f.path === path)?.selected) toggle(path)
              show(path)
              if (arrange) {
                const n = pages.findIndex((p) => sources[p.file]?.path === path)
                if (n >= 0) select(n)
              }
            }}
          />
        )}
      </div>
      <div className="inspector">
        <div className="pdfBar">
          <SlidersHorizontal />
          <strong>{arrange ? "Page organizer" : "Export settings"}</strong>
          <button
            className="push"
            title="Undo"
            disabled={!h.past.length}
            onClick={() => undo("undo")}
          >
            <Undo2 />
          </button>
          <button
            title="Redo"
            disabled={!h.future.length}
            onClick={() => undo("redo")}
          >
            <Redo2 />
          </button>
          <button title="Reset edits" onClick={() => undo("reset")}>
            <RotateCcw />
          </button>
        </div>
        <div className="inspectorBody">
          <small>{tool.description}</small>
          {file && (
            <strong>
              {chosen.length} {photosOnly ? "image" : "PDF"}
              {chosen.length === 1 ? "" : "s"} ·{" "}
              {size(chosen.reduce((n, f) => n + f.size, 0))}
              {ready ? " · " + pages.length + " pages" : ""}
            </strong>
          )}
          {combine && chosen.length > 128 && (
            <small>Select up to 128 inputs.</small>
          )}
          {arrange && (
            <Actions
              pages={ready ? pages : []}
              index={index}
              selected={ready ? selected : new Set()}
              action={action}
              reorder={reorder}
              pick={() => pick(false)}
              choose={choose}
            />
          )}
          {info?.scanned && (
            <small className="pdfAlert">
              No text detected on the first pages. Scanned pages require OCR.{" "}
              <button className="link" onClick={openOCR}>
                Open Text Recognition
              </button>
            </small>
          )}
          {signed && (
            <label className="check pdfAlert">
              <input
                type="checkbox"
                checked={acknowledged}
                onChange={(ev) => ack(ev.target.checked)}
              />
              I understand that editing invalidates signatures.
            </label>
          )}
          {locked && (
            <label className="check pdfAlert">
              <input
                type="checkbox"
                checked={plain}
                onChange={(ev) => allow(ev.target.checked)}
              />
              Allow unprotected output
            </label>
          )}
          {!photosOnly && (mode === "unlock" || result?.error || password) && (
            <form
              onSubmit={(ev) => {
                ev.preventDefault()
                open(input)
              }}
            >
              <label>
                Current PDF password
                <input
                  type="password"
                  autoComplete="off"
                  value={input}
                  onChange={(ev) => enter(ev.target.value)}
                />
              </label>
              <button className="link" disabled={!file || !desktop}>
                Open document
              </button>
            </form>
          )}
          {mode === "protect" && (
            <label>
              New password
              <input
                type="password"
                autoComplete="new-password"
                placeholder="At least 8 characters"
                value={newPassword}
                onChange={(ev) => protect(ev.target.value)}
              />
            </label>
          )}
          <Controls
            edit={e}
            update={update}
            photos={photos}
            selected={ready ? selected : new Set()}
          />
          {mode === "compress" && ok && <Estimate file={file} edit={recipe} />}
          {info && (
            <details open={mode === "info"}>
              <summary>Document details</summary>
              <small>
                {info.width.toFixed(1)} × {info.height.toFixed(1)} pt · Page 1
              </small>
              {Object.entries(info.metadata).map(([k, v]) => (
                <small key={k}>
                  <b>{k}</b> · {v}
                </small>
              ))}
            </details>
          )}
          {!desktop && <small>PDF processing requires the desktop app.</small>}
          {chosen.length > 1 && !combine && (
            <small>
              Previewing one file. These settings apply to all selected PDFs.
              Review signed and encrypted files before batch export.
            </small>
          )}
          <Destination {...destination} />
          <SaveSettings operation={{ tool: "pdf", edit: recipe }} />
        </div>
        <div className="exportAction">
          <Button
            disabled={!ok}
            onClick={() =>
              submit(
                (combine ? chosen.slice(0, 1) : chosen).map((f) => f.path),
                recipe,
              )
            }
          >
            Export{" "}
            {mode === "info"
              ? "JSON"
              : mode === "text"
                ? "text"
                : ["raster", "embedded"].includes(mode)
                  ? "images"
                  : mode === "split"
                    ? "PDFs"
                    : "PDF"}{" "}
            <ArrowRight />
          </Button>
          <small>Originals stay unchanged. Edits apply on export.</small>
        </div>
      </div>
    </section>
  )
}
