import SaveSettings from "../batch/SaveSettings"
import { useState, useEffect, useRef } from "react"
import { invoke } from "@tauri-apps/api/core"
import { Archive, Folder, File, ShieldCheck, PackageOpen } from "lucide-react"
import { desktop, size } from "../model"
import { Destination } from "../Workspace"
import { Button } from "@/components/ui/button"
import {
  Layout,
  Summary,
  Sources,
  Table,
  Tabs,
  type StudioProps,
} from "./Common"
type Action = "create" | "extract" | "test"
export type ArchiveEdit = {
  action: Action
  format: string
  level: number
  max_mib: number
  max_entries: number
  password?: string
  selected: string[]
}
type Entry = {
  name: string
  size: number
  packed: number | null
  folder: boolean
}
const formats = ["zip", "7z", "tar", "tar.gz", "gz"]
function guess(name: string) {
  const s = name.toLowerCase()
  return s.endsWith(".tgz")
    ? "tar.gz"
    : (formats.find((f) => s.endsWith("." + f)) ?? "zip")
}
export default function ArchiveStudio(
  p: StudioProps & { extract: boolean; submit: (e: ArchiveEdit) => void },
) {
  const files = p.files.filter((f) => f.selected)
  const [action, setAction] = useState<Action>(p.extract ? "extract" : "create")
  const create = action === "create"
  const [output, setOutput] = useState("zip")
  const [level, levelSet] = useState(3)
  const [password, secret] = useState("")
  const [max_mib, limit] = useState(32768)
  const [max_entries, entries] = useState(20000)
  const [query, search] = useState("")
  const [offset, page] = useState(0)
  const [rows, show] = useState<Entry[]>([])
  const [count, total] = useState(0)
  const [index, setIndex] = useState<{ id: number; bytes: number } | null>(null)
  const [busy, setBusy] = useState(false)
  const [error, fail] = useState("")
  const [selected, select] = useState<string[]>([])
  const path = files.length === 1 ? files[0].path : ""
  const format = create ? output : guess(files[0]?.name ?? "")
  const encrypted = format === "zip" || format === "7z"
  const valid =
    desktop &&
    !p.busy &&
    !busy &&
    (create
      ? files.length > 0 && (format !== "gz" || files.length === 1)
      : !!path) &&
    max_entries > 0 &&
    max_mib > 0
  const draft: ArchiveEdit = {
    action,
    format,
    level: format === "7z" ? Math.min(5, level) : level,
    max_mib,
    max_entries,
    password: encrypted ? password : "",
    selected: action === "extract" ? selected : [],
  }
  const sequence = useRef(0)
  useEffect(() => {
    setIndex(null)
    select([])
    page(0)
    show([])
    fail("")
    setBusy(false)
    return () => {
      sequence.current++
      if (desktop) void invoke("stop_file_view")
    }
  }, [path, format, password, max_mib, max_entries, action])
  useEffect(() => {
    if (!index) return
    let live = true
    const timer = setTimeout(
      () =>
        invoke<[number, Entry[]]>("archive_page", {
          query,
          offset,
          token: index.id,
        })
          .then(([n, items]) => {
            if (live) {
              show(items)
              total(n)
            }
          })
          .catch((e) => {
            if (live) fail(String(e))
          }),
      120,
    )
    return () => {
      live = false
      clearTimeout(timer)
    }
  }, [index, query, offset])
  async function browse() {
    const id = ++sequence.current
    setBusy(true)
    fail("")
    select([])
    setIndex(null)
    page(0)
    try {
      const bytes = await invoke<number>("archive_index", {
        path,
        edit: draft,
        token: id,
      })
      if (sequence.current === id) setIndex({ id, bytes })
    } catch (e) {
      if (sequence.current === id) fail(String(e))
    } finally {
      if (sequence.current === id) setBusy(false)
    }
  }
  function toggle(name: string) {
    select((old) =>
      old.includes(name) ? old.filter((s) => s !== name) : [...old, name],
    )
  }
  const input = files.reduce((sum, f) => sum + f.size, 0)
  return (
    <Layout
      summary={
        <Summary
          icon={create ? <Archive /> : <PackageOpen />}
          title={
            files.length
              ? files.length + " selected · " + size(input)
              : create
                ? "Pack files together"
                : "Look inside an archive"
          }
        >
          {create
            ? "Folder paths are preserved. Originals stay in place."
            : index
              ? size(index.bytes) + " expanded · " + size(input) + " packed"
              : "Choose one ZIP, 7z, TAR, TAR.GZ or GZIP file."}
        </Summary>
      }
      tools={
        <>
          <Tabs<Action>
            items={{ create: "Create", extract: "Extract", test: "Test" }}
            value={action}
            onChange={setAction}
          />
          {create ? (
            <>
              <label>
                Archive format
                <select
                  value={format}
                  onChange={(e) => setOutput(e.target.value)}
                >
                  {formats.map((f) => (
                    <option key={f} value={f}>
                      {f.toUpperCase()}
                    </option>
                  ))}
                </select>
              </label>
              {format === "gz" && (
                <small>
                  GZIP compresses a single file. For folders use TAR.GZ.
                </small>
              )}
              {format !== "tar" && (
                <label>
                  Compression level · {draft.level}
                  <input
                    type="range"
                    min={1}
                    max={format === "7z" ? 5 : 9}
                    value={draft.level}
                    onChange={(e) => levelSet(+e.target.value)}
                  />
                  <small>Lower is faster. Higher favors size.</small>
                </label>
              )}
            </>
          ) : (
            <>
              <h3>Extraction limits</h3>
              <div className="ft-pair">
                <label>
                  Expanded MiB
                  <input
                    type="number"
                    min="1"
                    max="1048576"
                    value={max_mib}
                    onChange={(e) => limit(+e.target.value)}
                  />
                </label>
                <label>
                  Entries
                  <input
                    type="number"
                    min="1"
                    max="100000"
                    value={max_entries}
                    onChange={(e) => entries(+e.target.value)}
                  />
                </label>
              </div>
              <small>
                Limits cover all entries, including skipped files. Additional
                safety caps apply.
              </small>
            </>
          )}
          {encrypted && (
            <label>
              {create ? "AES-256 password" : "Password"} · optional
              <input
                type="password"
                autoComplete="off"
                value={password}
                onChange={(e) => secret(e.target.value)}
              />
              {create && format === "zip" && (
                <small>ZIP entry names remain visible.</small>
              )}
            </label>
          )}
          {!create && (
            <button
              className="secondary"
              disabled={!valid && !busy}
              onClick={() =>
                busy ? void invoke("stop_file_view") : void browse()
              }
            >
              {busy ? "Cancel browsing" : "Browse contents"}
            </button>
          )}
          {error && <p role="alert">{error}</p>}
          <hr />
          {action !== "test" ? (
            <>
              <Destination {...p} />
              <SaveSettings operation={{ tool: "archive", edit: draft }} />
            </>
          ) : (
            <small>
              Read all entries and check available checksums without writing
              files.
            </small>
          )}
          {action === "extract" && (
            <small>
              Extract into a new folder. Leave all boxes empty to extract
              everything.
            </small>
          )}
          <Button
            className="ft-action"
            disabled={!valid}
            onClick={() => {
              p.submit(draft)
              secret("")
            }}
          >
            {create ? <Archive /> : <ShieldCheck />}
            {create
              ? "Create archive"
              : action === "test"
                ? "Test integrity"
                : selected.length
                  ? "Extract selection (" + selected.length + ")"
                  : "Extract all"}
          </Button>
        </>
      }
    >
      <Sources {...p} />
      {index && (
        <section className="panel ft-block">
          <div className="row">
            <h3>Contents · {count}</h3>
            <button
              className="link push"
              onClick={() => select([])}
              disabled={!selected.length}
            >
              Clear selection
            </button>
          </div>
          <input
            type="search"
            placeholder="Search archive…"
            aria-label="Search archive"
            value={query}
            onChange={(e) => {
              search(e.target.value)
              page(0)
            }}
          />
          <Table
            key={offset}
            count={rows.length}
            row={(i) => {
              const r = rows[i],
                dir = r.name.slice(0, r.name.lastIndexOf("/"))
              return (
                <>
                  {action === "extract" && (
                    <input
                      aria-label={r.name}
                      type="checkbox"
                      checked={selected.includes(r.name)}
                      onChange={() => toggle(r.name)}
                    />
                  )}
                  {r.folder ? <Folder /> : <File />}
                  <span title={r.name}>{r.name}</span>
                  {action === "extract" && r.name.includes("/") && (
                    <button
                      className="link"
                      title={"Select folder " + dir}
                      aria-pressed={selected.includes(dir)}
                      onClick={() => toggle(dir)}
                    >
                      {selected.includes(dir) ? "✓ Folder" : "Folder"}
                    </button>
                  )}
                  <small>
                    {r.packed != null && size(r.packed) + " → "}
                    {size(r.size)}
                  </small>
                </>
              )
            }}
          />
          {count > 128 && (
            <div className="row">
              <button
                className="link"
                disabled={!offset}
                onClick={() => page(offset - 128)}
              >
                Previous
              </button>
              {offset + 1}–{offset + rows.length}
              <button
                className="link"
                disabled={offset + 128 >= count}
                onClick={() => page(offset + 128)}
              >
                Next
              </button>
            </div>
          )}
        </section>
      )}
    </Layout>
  )
}
