import SaveSettings from "../batch/SaveSettings"
import { useState, useEffect } from "react"
import { invoke } from "@tauri-apps/api/core"
import {
  ArrowRight,
  FileText,
  Search,
  SlidersHorizontal,
  RotateCcw,
} from "lucide-react"
import { Button } from "@/components/ui/button"
import { Strip } from "../images/Editor"
import { DropZone, Destination, type DestinationProps } from "../Workspace"
import { desktop, size, type Info } from "../model"
import {
  kind,
  inputs,
  options,
  defaults,
  choose,
  label,
  type Edit,
  type Result,
} from "./plan"
import PreviewPane from "./Preview"
import "./studio.css"

type Props = DestinationProps & {
  openOCR: () => void
  id: string
  files: (Info & { selected: boolean })[]
  busy: boolean
  pick: (folder: boolean, recursive?: boolean) => void
  toggle: (p?: string) => void
  remove: (p?: string) => void
  submit: (paths: string[], edit: Edit) => void
}
const view = (path: string | null, edit: Partial<Edit> = {}, window = {}) =>
  invoke<Result>("document_view", { path, edit, window })

function usePreview(
  path: string | undefined,
  edit: Edit,
  sheet: number,
  query: string,
  offset: number,
) {
  const [response, set] = useState<{
    key: string
    result?: Result
    error?: string
  }>()
  const [office, setOffice] = useState<boolean>()
  const request = JSON.stringify({
    path,
    edit: {
      delimiter: edit.delimiter,
      encoding: edit.encoding,
      skip: edit.skip,
      ranges: edit.ranges,
    },
    window: { sheet, query, offset },
  })
  useEffect(() => {
    if (!desktop) return
    let live = true
    const timer = setTimeout(
      () => {
        const args = JSON.parse(request)
        view(args.path ?? null, args.edit, args.window)
          .then((result) => {
            if (live) {
              setOffice(result.office)
              set({ key: request, result: args.path ? result : undefined })
            }
          })
          .catch((e) => {
            if (live) set({ key: request, error: String(e) })
          })
      },
      query || edit.ranges ? 240 : 40,
    )
    return () => {
      live = false
      clearTimeout(timer)
      void view(null).catch(() => {})
    }
  }, [request, query, edit.ranges])
  return {
    ...(response?.key === request ? response : {}),
    office,
    previous: response?.result,
  }
}

export default function Studio({
  openOCR,
  id,
  files,
  busy,
  pick,
  toggle,
  remove,
  submit,
  ...destination
}: Props) {
  const [focus, show] = useState("")
  const selected = files.filter((f) => f.selected)
  const file = selected.find((f) => f.path === focus) ?? selected[0]
  return (
    <section className="studio docStudio">
      <Workspace
        key={file?.path ?? ""}
        {...{ id, file, busy, selected, submit, destination }}
      >
        {file?.name.toLowerCase().endsWith(".pdf") && (
          <button className="link" onClick={openOCR}>
            Scanned PDF? Open Text Recognition
          </button>
        )}
        {!files.length ? (
          <DropZone
            compact
            pick={pick}
            hint={inputs[id].split(" ").join(" · ").toUpperCase()}
          />
        ) : null}
        {!!files.length && (
          <Strip
            files={files}
            selected={selected.length}
            toggle={toggle}
            remove={remove}
            pick={pick}
            focus={file?.path ?? ""}
            onFocus={(p) => {
              if (!selected.some((f) => f.path === p)) toggle(p)
              show(p)
            }}
          />
        )}
      </Workspace>
    </section>
  )
}
function Workspace({
  id,
  file,
  busy,
  selected,
  submit,
  destination,
  children,
}: Pick<Props, "id" | "busy" | "submit"> & {
  file?: Info
  selected: Info[]
  destination: DestinationProps
  children: React.ReactNode
}) {
  const [edit, set] = useState({ ...defaults, format: "" })
  const [query, find] = useState("")
  const [offset, go] = useState(0)
  const [sheet, inspect] = useState(0)
  const type = kind(file?.name ?? "")
  const accepts = inputs[id].split(" ")
  const supported = accepts.includes(type)
  const grid = id === "spreadsheet"
  const { result, error, office, previous } = usePreview(
    supported ? file?.path : undefined,
    type === "pdf" ? edit : { ...edit, ranges: "" },
    sheet,
    query,
    offset,
  )
  const p = result?.preview
  const formats = previous ? options(id, previous) : []
  const format = formats.includes(edit.format)
    ? edit.format
    : (formats.find((f) => f !== type) ?? formats[0] ?? "")
  const batch = selected.every((f) => kind(f.name) === type)
  const patch = (next: Partial<Edit>) => {
    set({ ...edit, ...next })
    go(0)
  }
  const range =
    type === "pdf" || (!grid && ["pdf", "png", "jpg"].includes(format))
  const flat = type === "csv" || format === "csv" || format === "tables"
  const slides = ["png", "jpg"].includes(format)
  const message = !file
    ? "Select a file to preview."
    : !supported
      ? "Choose one of the listed input formats."
      : !desktop
        ? "Document preview requires the desktop app."
        : (error ?? "Reading document…")
  return (
    <>
      <div className="desk">
        {file && (
          <div className="studioCard docCard">
            <div className="docBar">
              <FileText />
              <strong title={file.name}>{file.name}</strong>
              <span>{size(file.size)}</span>
              <b>{type.toUpperCase()}</b>
            </div>
            {supported && desktop && (
              <div className="docTools">
                <label>
                  <Search />
                  <input
                    aria-label="Search preview"
                    placeholder={grid ? "Find a value" : "Find text"}
                    maxLength={64}
                    type="search"
                    value={query}
                    onChange={(e) => {
                      find(e.target.value)
                      go(0)
                    }}
                  />
                </label>
                {p && grid && p.sheets.length > 1 && (
                  <select
                    aria-label="Preview worksheet"
                    value={sheet}
                    onChange={(e) => {
                      inspect(+e.target.value)
                      go(0)
                    }}
                  >
                    {p.sheets.map((s, i) => (
                      <option key={i} value={i}>
                        {s}
                      </option>
                    ))}
                  </select>
                )}
                {p && !grid && (
                  <small>
                    {p.words.toLocaleString()} words ·{" "}
                    {p.characters.toLocaleString()} characters · {p.paragraphs}{" "}
                    paragraphs
                    {p.pages
                      ? " · " +
                        p.pages +
                        (id === "presentation" ? " slides" : " pages")
                      : ""}
                  </small>
                )}
              </div>
            )}
            {p ? (
              <PreviewPane
                key={[
                  query,
                  offset,
                  sheet,
                  edit.skip,
                  edit.encoding,
                  edit.delimiter,
                  edit.ranges,
                ].join(":")}
                data={p}
                offset={offset}
                go={go}
                query={query}
              />
            ) : (
              <div className="docMessage" role="status">
                {message}
              </div>
            )}
          </div>
        )}
        {children}
      </div>
      <div className="inspector">
        <div className="docBar">
          <SlidersHorizontal />
          <strong>
            {id === "extractText" ? "Extraction" : "Export"} settings
          </strong>
          <button
            className="push"
            title="Reset settings"
            onClick={() => {
              patch({ ...defaults, format: "" })
              find("")
              inspect(0)
            }}
          >
            <RotateCcw />
          </button>
        </div>
        <div className="inspectorBody">
          <div>
            <strong>
              Input · {supported ? type.toUpperCase() : "Auto-detect"}
            </strong>
            <small>{accepts.join(" · ").toUpperCase()}</small>
          </div>
          {!!format && (
            <label>
              Output format
              <select
                value={format}
                onChange={(e) =>
                  patch({
                    format: e.target.value,
                    ranges: type === "pdf" ? edit.ranges : "",
                  })
                }
              >
                {formats.map((f) => (
                  <option value={f} key={f}>
                    {label(f)}
                  </option>
                ))}
              </select>
            </label>
          )}
          {grid && p && p.sheets.length > 1 && (
            <details open>
              <summary>Worksheets · {edit.sheets.length || "All"}</summary>
              <label className="check">
                <input
                  type="checkbox"
                  checked={!edit.sheets.length}
                  onChange={(e) =>
                    patch({ sheets: e.target.checked ? [] : [sheet] })
                  }
                />{" "}
                All sheets
              </label>
              <div className="docSheets">
                {p.sheets.map((s, i) => (
                  <label key={i} className="check">
                    <input
                      type="checkbox"
                      checked={!edit.sheets.length || edit.sheets.includes(i)}
                      disabled={
                        edit.sheets.length === 1 && edit.sheets[0] === i
                      }
                      onChange={() =>
                        patch({
                          sheets: choose(edit.sheets, i, p.sheets.length),
                        })
                      }
                    />
                    {s}
                  </label>
                ))}
              </div>
              <small>One file per worksheet in workbook order.</small>
            </details>
          )}
          {flat && (
            <label>
              CSV delimiter
              <select
                value={edit.delimiter}
                onChange={(e) => patch({ delimiter: e.target.value })}
              >
                {[",", ";", "\t", "|"].map((d, i) => (
                  <option key={d} value={d}>
                    {["Comma", "Semicolon", "Tab", "Pipe"][i]}
                  </option>
                ))}
              </select>
            </label>
          )}
          {(["txt", "csv", "tsv", "md", "markdown", "html", "htm"].includes(
            type,
          ) ||
            ["csv", "tsv"].includes(format)) && (
            <label>
              Text encoding
              <select
                value={edit.encoding}
                onChange={(e) => patch({ encoding: e.target.value })}
              >
                <option value="utf-8">UTF-8</option>
                <option value="utf-16le">UTF-16 LE</option>
                <option value="windows-1252">Windows-1252</option>
              </select>
            </label>
          )}
          {grid && (
            <label>
              Skip leading rows
              <input
                type="number"
                min={0}
                max={10000}
                value={edit.skip}
                onChange={(e) =>
                  patch({
                    skip: Math.min(
                      10000,
                      Math.max(0, Math.trunc(+e.target.value)),
                    ),
                  })
                }
              />
            </label>
          )}
          {grid && format === "json" && (
            <label className="check">
              <input
                type="checkbox"
                checked={edit.headers}
                onChange={(e) => patch({ headers: e.target.checked })}
              />{" "}
              Use first row as property names
            </label>
          )}
          {range && (
            <label>
              {id === "presentation" ? "Slides" : "Pages"}
              <input
                value={edit.ranges}
                placeholder="All · e.g. 1-3, 7"
                onChange={(e) => patch({ ranges: e.target.value })}
              />
            </label>
          )}
          {slides && (
            <label>
              Resolution
              <select
                value={edit.dpi}
                onChange={(e) => patch({ dpi: +e.target.value })}
              >
                {[72, 144, 300].map((n) => (
                  <option key={n} value={n}>
                    {n} DPI
                  </option>
                ))}
              </select>
            </label>
          )}
          {format && (
            <small className="docNote">
              {grid
                ? "Data export drops formatting, charts and most formulas. Check cached values and dates. CSV and TSV escape formula-like strings."
                : slides
                  ? "Each slide becomes a flat image. Text is no longer editable."
                  : format === "pdf" ||
                      (format === "docx" &&
                        ["doc", "odt", "rtf"].includes(type))
                    ? "Layout may change if fonts are missing. The preview shows extracted text only."
                    : format === "docx"
                      ? "Editable paragraphs only. Check reading order. Layout, tables and images are lost."
                      : format === "images"
                        ? "Original supported raster assets, including duplicates or unused items."
                        : format === "tables"
                          ? "Table rows are combined without styles or merged cells."
                          : "Text export loses page layout, images and styling. Active content and external links are excluded."}
            </small>
          )}
          <small>
            {!desktop
              ? "Document processing requires the desktop app."
              : office === false
                ? "Install LibreOffice in its standard location for layout, legacy documents and PDF export."
                : office
                  ? "LibreOffice detected · Local processing"
                  : "Local processing only"}
          </small>
          {selected.length > 1 && (
            <small>
              {batch
                ? "Settings apply to all selected files."
                : "Select one input format per batch."}
            </small>
          )}
          <Destination {...destination} />
          <SaveSettings
            operation={{ tool: "document", edit: { ...edit, format } }}
          />
        </div>
        <div className="exportAction">
          <Button
            disabled={!format || !desktop || busy || !batch || !p || p.scanned}
            onClick={() =>
              submit(
                selected.map((f) => f.path),
                { ...edit, format },
              )
            }
          >
            Export{" "}
            {selected.length > 1
              ? selected.length + " files"
              : format === "images"
                ? "images"
                : format === "tables"
                  ? "CSV"
                  : format.toUpperCase()}
            <ArrowRight />
          </Button>
        </div>
      </div>
    </>
  )
}
