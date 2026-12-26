import SaveSettings from "../batch/SaveSettings"
import { useEffect, useState, useReducer, useRef } from "react"
import { invoke, convertFileSrc } from "@tauri-apps/api/core"
import { ScanText, WandSparkles, ArrowRight, Copy } from "lucide-react"
import { Button } from "@/components/ui/button"
import { desktop } from "../model"
import { Destination } from "../Workspace"
import { Layout, Summary, Sources, type StudioProps } from "../filetools/Common"
import Canvas from "./Canvas"
import Models from "./Models"
import { defaults, paint, formats, type Edit } from "./plan"
import "./vision.css"

type Props = StudioProps & {
  ocr: boolean
  submit: (paths: string[], edit: Edit) => void
}
type Page = {
  page: number
  text: string
  confidence: number | null
  rotation: number
  embedded: boolean
}
type Reply = { key?: string; pages?: Page[] }
function Transcript({
  pages,
  text,
  change,
}: {
  pages: Page[]
  text: string
  change: (s: string) => void
}) {
  const ref = useRef<HTMLTextAreaElement>(null)
  const [q, find] = useState(""),
    [status, note] = useState("")
  function next() {
    const el = ref.current!
    const value = text.toLowerCase(),
      term = q.toLowerCase()
    let start = value.indexOf(term, el.selectionEnd)
    if (start < 0) start = value.indexOf(term)
    if (start < 0) return note("No match")
    el.focus()
    el.setSelectionRange(start, start + term.length)
    el.scrollTop = Math.max(
      0,
      (value.slice(0, start).split("\n").length - 3) * 22,
    )
    note("")
  }
  return (
    <section className="panel ft-block vtext">
      <div className="row">
        <strong>Recognized text</strong>
        <button
          className="link push"
          disabled={!text}
          onClick={async () => {
            try {
              await navigator.clipboard.writeText(text)
              note("Copied")
            } catch {
              ref.current?.select()
              note(
                document.execCommand("copy")
                  ? "Copied"
                  : "Use Ctrl / ⌘ C to copy.",
              )
            }
          }}
        >
          <Copy /> Copy
        </button>
      </div>
      <div className="vconfidence">
        {pages.map((p) => (
          <span key={p.page}>
            Page {p.page} ·{" "}
            {p.embedded ? "Existing text" : p.confidence + "% confidence"}
            {p.rotation ? " · " + p.rotation + "°" : ""}
          </span>
        ))}
      </div>
      <div className="row">
        <input
          type="search"
          placeholder="Search text"
          aria-label="Find recognized text"
          value={q}
          onChange={(e) => find(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter" && q) next()
          }}
        />
        <button className="secondary" disabled={!q} onClick={next}>
          Next
        </button>
      </div>
      <textarea
        ref={ref}
        aria-label="Recognized text"
        value={text}
        rows={7}
        placeholder="No text found. Try another region or enhance contrast."
        onChange={(e) => change(e.target.value)}
      />
      {status && <small role="status">{status}</small>}
    </section>
  )
}
export default function Studio(props: Props) {
  const [focus, choose] = useState("")
  const selected = props.files.filter((f) => f.selected)
  const file = selected.find((f) => f.path === focus) ?? selected[0]
  return (
    <Workspace
      key={file?.path ?? ""}
      {...props}
      file={file}
      selected={selected}
      focus={choose}
    />
  )
}
function Workspace(
  p: Props & {
    selected: Props["files"]
    file?: Props["files"][number]
    focus: (path: string) => void
  },
) {
  const { ocr, file, selected } = p
  const [edit, set] = useState(() => defaults(ocr))
  const [history, draw] = useReducer(paint, { done: [], next: [] })
  const [error, fail] = useState(""),
    [busy, working] = useState(false)
  const [pages, receive] = useState<Page[]>([]),
    [text, write] = useState(""),
    [dirty, modified] = useState(false)
  const [mask, result] = useState("")
  const id = useRef(0)
  const paths = selected
    .filter((f) => f.path !== edit.backdrop)
    .map((f) => f.path)
  const pdf = file && /\.pdf$/i.test(file.name)
  const ready =
    desktop &&
    file &&
    !p.busy &&
    !busy &&
    paths.length > 0 &&
    (edit.background !== "image" || !!edit.backdrop)
  const recipe = { ...edit, strokes: history.done }
  function stop(clear = false) {
    id.current++
    working(false)
    if (desktop)
      void invoke("vision", { request: { kind: "stop", clear } }).catch((e) =>
        fail(String(e)),
      )
  }
  function patch(update: Partial<Edit>) {
    if (ocr && !update.format) {
      stop()
      receive([])
      write("")
      modified(false)
    }
    if (update.model) {
      result("")
      stop(true)
    }
    set((e) => ({ ...e, ...update }))
  }
  async function run() {
    if (!file || !desktop) return
    const token = ++id.current
    fail("")
    working(true)
    try {
      const r = await invoke<Reply>("vision", {
        request: { kind: "preview", path: file.path, edit: recipe },
      })
      if (token !== id.current) return
      if (r.key) result(convertFileSrc(r.key, "pdfview"))
      if (r.pages) {
        receive(r.pages)
        write(r.pages.map((s) => s.text).join("\n\n"))
        modified(false)
      }
    } catch (e) {
      if (token === id.current) fail(String(e))
    } finally {
      if (token === id.current) working(false)
    }
  }
  useEffect(() => {
    if (!mask || ocr || (edit.background === "image" && !edit.backdrop)) return
    const timer = setTimeout(() => void run(), 220)
    return () => clearTimeout(timer)
  }, [edit, history])
  useEffect(() => {
    if (!desktop) return
    const paste = (e: ClipboardEvent) => {
      const file = e.clipboardData?.files[0]
      if (!file?.type.startsWith("image/")) return
      e.preventDefault()
      if (file.size > 16 * 1024 * 1024 || file.type !== "image/png") {
        fail("Paste a PNG screenshot up to 16 MiB, or add the image as a file.")
        return
      }
      void file
        .arrayBuffer()
        .then((data) => invoke("vision_paste", data))
        .catch((e) => fail(String(e)))
    }
    if (ocr) window.addEventListener("paste", paste)
    return () => {
      window.removeEventListener("paste", paste)
      id.current++
      void invoke("vision", { request: { kind: "stop", clear: true } })
    }
  }, [ocr])
  const batch = paths.length > 1
  const single = history.done.length > 0 || (dirty && edit.format !== "pdf")
  const target = single ? [file?.path ?? ""] : paths
  const color =
    "#" + edit.color.map((c) => c.toString(16).padStart(2, "0")).join("")
  return (
    <Layout
      summary={
        file && desktop ? (
          <Canvas
            file={file}
            ocr={ocr}
            mask={mask}
            region={edit.region}
            select={(region) => patch({ region })}
            history={history}
            draw={draw}
          />
        ) : (
          <Summary
            icon={ocr ? <ScanText /> : <WandSparkles />}
            title={
              ocr ? "Read scans and screenshots" : "Isolate the foreground"
            }
          >
            {ocr
              ? "Add an image or PDF, or paste a PNG screenshot."
              : "Keep the original resolution. Export a transparent PNG or WebP."}
          </Summary>
        )
      }
      tools={
        <>
          <Models
            ocr={ocr}
            value={edit.model}
            change={(model) => patch({ model })}
          />
          {selected.length > 1 && (
            <label>
              Preview file · {selected.length} selected
              {selected.length > 100 ? (
                <input
                  type="number"
                  min={1}
                  max={selected.length}
                  defaultValue={file ? selected.indexOf(file) + 1 : 1}
                  onBlur={(e) => {
                    const next = selected[+e.target.value - 1]
                    if (next) p.focus(next.path)
                  }}
                />
              ) : (
                <select
                  value={file?.path}
                  onChange={(e) => p.focus(e.target.value)}
                >
                  {selected.map((f) => (
                    <option key={f.path} value={f.path}>
                      {f.name}
                    </option>
                  ))}
                </select>
              )}
            </label>
          )}
          {ocr ? (
            <>
              <h3>Prepare for recognition</h3>
              {(
                [
                  "Reduce noise",
                  "Enhance contrast",
                  "Straighten scans",
                  "Auto-rotate",
                ] as const
              ).map((label, i) => (
                <label key={i} className="row">
                  <input
                    type="checkbox"
                    checked={!!(edit.flags & (1 << i))}
                    onChange={() => patch({ flags: edit.flags ^ (1 << i) })}
                  />
                  {label}
                </label>
              ))}
              {(pdf || !file) && (
                <label>
                  PDF pages
                  <input
                    placeholder="All pages or 1-3, 5"
                    value={edit.pages}
                    onChange={(e) => patch({ pages: e.target.value })}
                  />
                </label>
              )}
              <small>
                English · Paste a PNG with Ctrl / ⌘ V. Choose an output folder
                for pasted images.
              </small>
            </>
          ) : (
            <>
              <h3>Background</h3>
              <select
                aria-label="Background"
                value={edit.background}
                onChange={(e) =>
                  patch({
                    background: e.target.value as Edit["background"],
                    backdrop: undefined,
                  })
                }
              >
                <option value="transparent">Transparent</option>
                <option value="solid">Solid color</option>
                <option value="blur">Blur original</option>
                <option value="image">Custom image</option>
              </select>
              {edit.background === "image" && (
                <label>
                  Replacement image
                  <select
                    value={edit.backdrop ?? ""}
                    onChange={(e) =>
                      patch({ backdrop: e.target.value || undefined })
                    }
                  >
                    <option value="">Select from added files</option>
                    {p.files
                      .filter((f) => f.image && f.path !== file?.path)
                      .map((f) => (
                        <option key={f.path} value={f.path}>
                          {f.name}
                        </option>
                      ))}
                  </select>
                  <button className="link" onClick={() => p.pick(false)}>
                    Add image
                  </button>
                </label>
              )}
              {edit.background === "solid" && (
                <label>
                  Background color
                  <input
                    type="color"
                    value={color}
                    onChange={(e) =>
                      patch({
                        color: [1, 3, 5].map((i) =>
                          parseInt(e.target.value.slice(i, i + 2), 16),
                        ) as Edit["color"],
                      })
                    }
                  />
                </label>
              )}
              <h3>Refine edges</h3>
              {(
                [
                  ["shift", "Mask adjustment", -120, 120],
                  ["smooth", "Smoothing", 0, 100],
                  ["feather", "Feather", 0, 25],
                  ["blur", "Blur radius", 1, 32],
                ] as const
              ).map(([key, label, min, max]) =>
                key === "blur" && edit.background !== "blur" ? null : (
                  <label key={key}>
                    <span>
                      {label} · {edit[key]}
                    </span>
                    <input
                      type="range"
                      min={min}
                      max={max}
                      value={edit[key]}
                      onChange={(e) => patch({ [key]: +e.target.value })}
                    />
                  </label>
                ),
              )}
            </>
          )}
          {busy ? (
            <button className="secondary" onClick={() => stop()}>
              Cancel preview
            </button>
          ) : (
            <Button
              className="ft-action"
              disabled={!ready}
              onClick={() => void run()}
            >
              {ocr ? (
                <>
                  <ScanText />
                  Recognize text
                </>
              ) : (
                <>
                  <WandSparkles />
                  Remove background
                </>
              )}
            </Button>
          )}
          <small role="status">
            {busy
              ? "Processing locally…"
              : ocr
                ? "Review recognized text before sharing."
                : "Use Erase and Restore on the preview to correct fine edges."}
          </small>
          {error && (
            <div role="alert" className="ft-note">
              {error}
            </div>
          )}
          <hr />
          <label>
            Export format
            <select
              value={edit.format}
              onChange={(e) => patch({ format: e.target.value })}
            >
              {Object.entries(formats(ocr)).map(([k, v]) => (
                <option value={k} key={k}>
                  {v} (.{k})
                </option>
              ))}
            </select>
          </label>
          {edit.format === "pdf" && (
            <small>
              Retains all pages. Adds invisible text to selected scanned pages
              only. Existing text layers and appearance are preserved. Editor
              changes are excluded.
            </small>
          )}
          {batch && (
            <small>
              {single
                ? "Brush or text changes apply to the preview file only."
                : "Settings apply to all selected inputs."}
            </small>
          )}
          <Destination {...p} />
          <SaveSettings operation={{ tool: "vision", edit: recipe }} />
          <Button
            disabled={!ready}
            className="ft-action"
            onClick={() =>
              p.submit(target, {
                ...recipe,
                text: dirty && edit.format !== "pdf" ? text : undefined,
              })
            }
          >
            Export{" "}
            {target.length > 1
              ? target.length + " files"
              : edit.format.toUpperCase()}
            <ArrowRight />
          </Button>
        </>
      }
    >
      {pages.length > 0 && (
        <Transcript
          pages={pages}
          text={text}
          change={(s) => {
            write(s)
            modified(true)
          }}
        />
      )}
      <Sources {...p} />
    </Layout>
  )
}
