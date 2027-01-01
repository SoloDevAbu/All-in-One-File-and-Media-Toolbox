import { useEffect, useMemo, useState } from "react"
import { invoke } from "@tauri-apps/api/core"
import {
  Bookmark,
  Clock3,
  Layers3,
  Play,
  Workflow,
  RotateCcw,
} from "lucide-react"
import { Button } from "@/components/ui/button"
import { desktop, fileName, size, displayPath, type Info } from "../model"
import FilesPanel from "../FilesPanel"
import { Destination, DropZone, type DestinationProps } from "../Workspace"
import {
  make,
  plan,
  validate,
  preflight,
  fileType,
  extension,
  portable,
  type Plan,
} from "./plan"
import { presets, remember, save } from "./store"
import Library from "./Library"
import History from "./History"
import { Editor } from "./Editor"
import "./studio.css"

type View = "batch" | "workflow" | "presets" | "history"
type FileItem = Info & { selected: boolean }
export type Draft = {
  name: string
  plan: Plan
  id?: string
  paths?: string[]
  resume?: string
}
type Review = {
  id: string
  plan: Plan
  paths: string[]
  destination: string | null
  skipped: number
}
type Props = DestinationProps & {
  page: View
  go: (
    page: Exclude<View, "history"> | "Processing Queue" | "Processing History",
  ) => void
  draft?: Draft
  edit: (p: Draft) => void
  files: FileItem[]
  pick: (folder: boolean, recursive: boolean) => void
  bulk: (paths: Set<string>, on: boolean) => void
  toggle: (path?: string) => void
  remove: (path?: string) => void
  busy: boolean
  fail: (e: unknown) => void
}
const fresh = (): Draft => ({ name: "My workflow", plan: plan(make("image")) })
const nav = [
  ["batch", Layers3, "Batch"],
  ["workflow", Workflow, "Workflow"],
  ["presets", Bookmark, "Presets"],
  ["history", Clock3, "History"],
] as const
export default function Studio(props: Props) {
  const { page, go, edit, fail } = props
  function apply(d: Draft) {
    edit(d)
    go("workflow")
  }
  return (
    <section className="flow">
      <div className="flowNav">
        {nav.map(([v, Icon, label]) => (
          <button
            key={v}
            aria-pressed={page === v}
            onClick={() => go(v === "history" ? "Processing History" : v)}
          >
            <Icon />
            {label}
          </button>
        ))}
      </div>
      {page === "presets" ? (
        <Library apply={apply} fail={fail} />
      ) : page === "history" ? (
        <History apply={apply} fail={fail} />
      ) : (
        <Builder {...props} />
      )}
    </section>
  )
}
function Builder(p: Props) {
  const { files, edit, fail, go, page, directory } = p
  const draft = p.draft ?? fresh(),
    recipe = draft.plan
  const [kind, type] = useState("All"),
    [suffix, ext] = useState(""),
    [minimum, min] = useState(""),
    [maximum, max] = useState("")
  const [note, message] = useState(""),
    [mark, watermark] = useState(""),
    [busy, setBusy] = useState(false)
  const [recover, review] = useState<Review[]>([])
  function load() {
    if (desktop)
      invoke<Review[]>("automation", { request: { kind: "review" } })
        .then(review)
        .catch(fail)
  }
  useEffect(load, [])
  const paths = useMemo(
    () => (draft.paths ? new Set(draft.paths) : null),
    [draft.paths],
  )
  const visible = useMemo(() => {
    const include = suffix
      .toLowerCase()
      .split(/[\s,.]+/)
      .filter(Boolean)
    return files.filter((f) => {
      const x = extension(f.name)
      return (
        (!paths || paths.has(f.path)) &&
        (kind === "All" || kind === fileType(x)) &&
        (!include.length || include.includes(x)) &&
        f.size >= Number(minimum) * 1048576 &&
        (!maximum || f.size <= Number(maximum) * 1048576)
      )
    })
  }, [files, paths, kind, suffix, minimum, maximum])
  const selected = useMemo(() => visible.filter((f) => f.selected), [visible])
  const types = useMemo(
    () => [...new Set(selected.map((f) => extension(f.name)))],
    [selected],
  )
  const preview = useMemo(() => preflight(recipe, types), [recipe, types])
  const ordered = draft.paths ?? selected.map((f) => f.path)
  const needsMark = recipe.steps.some((s) => s.kind === "media" && s.watermark)
  function change(part: Partial<Plan>) {
    edit({ ...draft, plan: { ...recipe, ...part } })
    message("")
  }
  function problem() {
    try {
      validate(recipe)
    } catch (e) {
      return String(e)
    }
    const i = preview.findIndex((v) => v.message)
    if (i >= 0) return "Step " + (i + 1) + " · " + preview[i].message
    if (paths && selected.length !== paths.size)
      return "Reselect the requested inputs in their original folders."
    if (needsMark && !mark.trim())
      return "Enter the watermark text for this run."
    return ""
  }
  const issue = problem()
  const group = recipe.steps.some(
    (s) =>
      (s.kind === "archive" && s.format !== "gz") ||
      (s.kind === "pdf" && ["merge", "images"].includes(s.mode)) ||
      (s.kind === "media" && s.merge),
  )
  const template = selected[0]?.name.replace(/\.[^.]+$/, "") ?? "sample"
  const example = recipe.pattern
    .replaceAll("{n}", "1")
    .replaceAll("{name}", () => template)
  const runButton = (
    <Button
      disabled={!desktop || !!issue || !selected.length || busy || p.busy}
      onClick={() => void start()}
    >
      <Play />
      {busy ? "Validating…" : draft.resume ? "Resume pending" : "Run batch"}
    </Button>
  )

  async function start() {
    if (!desktop || issue || !selected.length || busy || p.busy) return
    setBusy(true)
    const batch =
      Date.now() * 1000 + (crypto.getRandomValues(new Uint16Array(1))[0] % 1000)
    remember(batch, recipe)
    try {
      await invoke("automation", {
        request: {
          kind: "start",
          batch,
          plan: recipe,
          paths: ordered,
          directory,
          mark,
          resume: draft.resume ?? null,
        },
      })
      edit({ ...draft, paths: undefined, resume: undefined })
      go("Processing Queue")
    } catch (e) {
      fail(e)
    } finally {
      setBusy(false)
    }
  }
  async function store(copy: boolean) {
    const { name } = portable(recipe, draft.name.trim())
    const existing =
      !copy && draft.id
        ? (await presets()).find((x) => x.id === draft.id)
        : undefined
    const id = existing?.id ?? crypto.randomUUID()
    await save({
      name,
      plan: recipe,
      id,
      recent: Date.now(),
      favorite: existing?.favorite ?? false,
    })
    edit({ ...draft, name, id })
    message("Saved to Preset Library")
  }
  const choose = (folder: boolean) => p.pick(folder, true)
  const sources = (
    <div className="flowSources">
      <div className="panel">
        <div className="row">
          <h3>Inputs</h3>
          <span className="flowPill push">
            {selected.length.toLocaleString()} selected
          </span>
        </div>
        {paths && (
          <div>
            <small>
              {draft.resume ? "Recovery" : "Retry"} · {paths.size} required ·{" "}
              {draft.paths!.slice(0, 4).map(fileName).join(", ")}
            </small>
            <button
              className="link"
              onClick={() =>
                edit({ ...draft, paths: undefined, resume: undefined })
              }
            >
              Leave review
            </button>
          </div>
        )}
        <div className="flowFields">
          <label>
            File type
            <select value={kind} onChange={(e) => type(e.target.value)}>
              {[
                "All",
                "Image",
                "Video",
                "Audio",
                "PDF",
                "Document",
                "Archive",
                "Other",
              ].map((x) => (
                <option key={x}>{x}</option>
              ))}
            </select>
          </label>
          <label>
            Extensions
            <input
              placeholder="jpg, png"
              value={suffix}
              onChange={(e) => ext(e.target.value)}
            />
          </label>
          <label>
            Min MiB
            <input
              type="number"
              min="0"
              placeholder="0"
              value={minimum}
              onChange={(e) => min(e.target.value)}
            />
          </label>
          <label>
            Max MiB
            <input
              type="number"
              min="0"
              placeholder="Any"
              value={maximum}
              onChange={(e) => max(e.target.value)}
            />
          </label>
        </div>
        {files.length > 0 && (
          <small>
            {visible.length} of {files.length} visible ·{" "}
            {size(selected.reduce((sum, f) => sum + f.size, 0))} selected
          </small>
        )}
      </div>
      {visible.length ? (
        <FilesPanel
          files={visible}
          selectedCount={selected.length}
          toggle={(path) =>
            path
              ? p.toggle(path)
              : p.bulk(
                  new Set(visible.map((f) => f.path)),
                  selected.length !== visible.length,
                )
          }
          remove={p.remove}
          pick={choose}
        />
      ) : files.length ? (
        <div className="panel">
          No matching inputs.{" "}
          <button className="link" onClick={() => choose(false)}>
            Add files
          </button>{" "}
          ·{" "}
          <button className="link" onClick={() => choose(true)}>
            Add folder
          </button>
        </div>
      ) : (
        <DropZone pick={choose} compact />
      )}
      <small>
        Folders include subfolders. Only visible selected files run.
      </small>
    </div>
  )
  const workflow = (
    <div className="panel">
      <div className="row">
        <h3>Processing steps</h3>
        <button className="link push" onClick={() => edit(fresh())}>
          <RotateCcw /> Reset
        </button>
      </div>
      <Editor
        steps={recipe.steps}
        preview={preview}
        change={(steps) => change({ steps })}
      />
      {needsMark && (
        <label>
          Watermark · never saved
          <input
            value={mark}
            maxLength={80}
            onChange={(e) => watermark(e.target.value)}
          />
        </label>
      )}
      <div className="row flowSave">
        <input
          className="grow"
          aria-label="Preset name"
          placeholder="Preset name"
          value={draft.name}
          onChange={(e) => edit({ ...draft, name: e.target.value })}
        />
        <button className="link" onClick={() => void store(false).catch(fail)}>
          <Bookmark />
          {draft.id ? "Update" : "Save preset"}
        </button>
        {draft.id && (
          <button className="link" onClick={() => void store(true).catch(fail)}>
            Save copy
          </button>
        )}
      </div>
      {note && <small role="status">{note}</small>}
    </div>
  )
  const output = (
    <div className="panel flowOutput">
      <Destination {...p} />
      <label>
        Filename template
        <input
          value={recipe.pattern}
          onChange={(e) => change({ pattern: e.target.value })}
        />
      </label>
      <small>
        Use {"{name}"} and {"{n}"}. The output format supplies the extension.
      </small>
      <label className="flowToggle">
        <input
          type="checkbox"
          checked={recipe.folders}
          onChange={(e) => change({ folders: e.target.checked })}
        />
        Preserve folders
      </label>
      <label className="flowToggle">
        <input
          type="checkbox"
          checked={recipe.stop}
          onChange={(e) => change({ stop: e.target.checked })}
        />
        Stop remaining jobs on error
      </label>
      <div className="flowCheck">
        <strong>
          Preflight · {recipe.steps.length}{" "}
          {recipe.steps.length === 1 ? "step" : "steps"}
        </strong>
        <small>
          {issue ||
            (!desktop
              ? "Use the desktop app to process files."
              : !selected.length
                ? "Select inputs to check compatibility."
                : "Ready to queue · originals stay unchanged")}
        </small>
        {recipe.steps.some((s) => s.kind === "extract") && (
          <small>
            Archive contents are checked during extraction. Add a filter before
            format-specific operations.
          </small>
        )}
      </div>
    </div>
  )
  return (
    <div
      onKeyDown={(e) => {
        if (e.key === "Enter" && (e.metaKey || e.ctrlKey)) {
          e.preventDefault()
          void start()
        }
      }}
    >
      {recover.map((r) => (
        <div className="panel" key={r.id}>
          <strong>Interrupted batch · {r.paths.length} pending</strong>
          <small>
            {r.skipped} publication attempts excluded. Check existing outputs
            first. Destination ·{" "}
            {r.destination ? displayPath(r.destination) : "Source folders"}
          </small>
          <div className="row">
            <button
              disabled={!r.paths.length}
              className="link"
              onClick={() =>
                edit({
                  plan: r.plan,
                  name: "Recovered settings",
                  paths: r.paths,
                  resume: r.id,
                })
              }
            >
              Review pending files
            </button>
            <button
              className="link"
              onClick={() => {
                if (
                  confirm("Discard the checkpoint? No output will be deleted.")
                )
                  invoke("automation", {
                    request: { kind: "discard", id: r.id },
                  })
                    .then(load)
                    .catch(fail)
              }}
            >
              Discard checkpoint
            </button>
          </div>
        </div>
      ))}
      <div className="row flowReady">
        <div className="grow">
          <strong>
            {selected.length} {selected.length === 1 ? "input" : "inputs"} ·{" "}
            {group
              ? "grouped output"
              : recipe.steps.length +
                (recipe.steps.length === 1 ? " step" : " steps")}
          </strong>
          <small title={issue}>
            {issue || "Output name · " + example + " · no overwrite"}
          </small>
        </div>
        {runButton}
      </div>
      <div className="flowGrid">
        <div>{page === "workflow" ? workflow : sources}</div>
        <div>
          {page === "workflow" ? sources : workflow}
          {output}
        </div>
      </div>
    </div>
  )
}
