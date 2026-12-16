import { useEffect, useState } from "react"
import { invoke } from "@tauri-apps/api/core"
import {
  ArrowRight,
  Check,
  Copy,
  File,
  FolderOpen,
  Image,
  Music,
  Plus,
  RotateCcw,
  Upload,
  Video,
  X,
} from "lucide-react"
import { Button } from "@/components/ui/button"
import { tools, type Tool } from "./catalog"
import {
  desktop,
  active,
  size,
  fileName,
  displayPath,
  type Info,
  type Job,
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
    let live = true
    invoke<string>("preview", { path: file.path })
      .then((url) => {
        if (live) setImage(url)
      })
      .catch(() => setImage(""))
    return () => {
      live = false
    }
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
  const selected = files.filter((f) => f.selected)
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
      <div className="fileList">
        {files.map((f) => (
          <div className="row file" key={f.path}>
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
            <button title={"Remove " + f.name} onClick={() => remove(f.path)}>
              <X />
            </button>
          </div>
        ))}
      </div>
    </section>
  )
}

type DestinationProps = {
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

export function Controls({
  tool,
  ready,
  run,
  settings,
  ...props
}: DestinationProps & {
  settings: Settings
  tool: Tool
  ready: boolean
  run: (value: string, report: boolean) => void
}) {
  const [value, setValue] = useState(tool === "checksum" ? "SHA-256" : "png")
  const [report, setReport] = useState(false)
  const conversion = tool === "convert"
  return (
    <section className="panel settings">
      {tool !== "info" && (
        <label className="row">
          <strong>{conversion ? "Convert to" : "Algorithm"}</strong>
          <select
            className="push"
            value={value}
            onChange={(e) => setValue(e.target.value)}
          >
            {(conversion
              ? ["png", "jpg", "webp"]
              : ["SHA-256", "SHA-1", "MD5"]
            ).map((x) => (
              <option key={x} value={x}>
                {x.toUpperCase()}
              </option>
            ))}
          </select>
        </label>
      )}
      {conversion ? (
        <p>
          Static JPG, PNG or WebP up to 64 MiB and 20 MP. Metadata is removed.
          JPEG uses a white background.
        </p>
      ) : (
        <label className="row">
          <input
            type="checkbox"
            checked={report}
            onChange={(e) => setReport(e.target.checked)}
          />
          Save a {tool === "info" ? "JSON" : "text"} report per file
        </label>
      )}
      {(conversion || report) && (
        <>
          <Destination {...props} />
          <small>
            Suffix: {settings.suffix || "none"} ·{" "}
            {settings.overwrite
              ? "Replace existing outputs for single jobs"
              : "Keep both on conflicts"}
          </small>
        </>
      )}
      <div className="row">
        {!desktop && <small>Processing requires the desktop app.</small>}
        <Button
          className="push"
          disabled={!ready || !desktop}
          onClick={() => run(value, report)}
        >
          {conversion
            ? "Convert images"
            : tool === "checksum"
              ? "Generate checksums"
              : "Inspect files"}
          <ArrowRight />
        </Button>
      </div>
    </section>
  )
}

function Result({ job }: { job: Job }) {
  const [copied, setCopied] = useState("")
  const text =
    job.options.operation.tool === "checksum"
      ? job.output?.value
      : job.output?.path || job.output?.value
  const info: Info | undefined =
    job.options.operation.tool === "info"
      ? JSON.parse(job.output!.value)
      : undefined
  return (
    <div className="result">
      {info ? (
        <dl>
          {Object.entries({
            ...info,
            path: displayPath(info.path),
            modified:
              info.modified == null
                ? "Unknown"
                : new Date(info.modified * 1000).toLocaleString(),
            size: info.size + " bytes",
            dimensions: info.dimensions?.join(" × "),
          })
            .filter(([key, val]) => key !== "image" && val != null)
            .map(([key, val]) => (
              <div key={key}>
                <dt>{key}</dt>
                <dd>{String(val)}</dd>
              </div>
            ))}
        </dl>
      ) : (
        <code>{job.output?.value}</code>
      )}
      {job.output?.path && <p>{displayPath(job.output.path)}</p>}
      <button
        className="link"
        onClick={async () => {
          try {
            await navigator.clipboard.writeText(displayPath(text ?? ""))
            setCopied("Copied")
          } catch {
            setCopied("Select the text to copy manually")
          }
        }}
      >
        {copied ? <Check /> : <Copy />}
        {copied ||
          (job.output?.path && job.options.operation.tool !== "checksum"
            ? "Copy path"
            : "Copy result")}
      </button>
    </div>
  )
}
export function Jobs({
  jobs,
  cancel,
  retry,
  clear,
  history,
}: {
  jobs: Job[]
  cancel: (id: number) => void
  retry: (job: Job) => void
  clear: () => void
  history: boolean
}) {
  if (!jobs.length)
    return (
      <div className="empty">
        {history ? "No processing history yet." : "Your queue is empty."}
      </div>
    )
  return (
    <>
      <div className="row">
        <small>
          {history
            ? "Last 50 finished jobs on this device"
            : "Jobs in this session"}
        </small>
        {jobs.some((j) => !active(j)) && (
          <button className="link push" onClick={clear}>
            {history ? "Clear history" : "Clear finished"}
          </button>
        )}
      </div>
      {jobs.map((job) => {
        const op = job.options.operation
        return (
          <article key={job.id} className="panel job">
            <div className="row">
              <div className="grow">
                <strong>{fileName(job.source)}</strong>
                <small>
                  {tools.find((t) => t.id === op.tool)?.title}{" "}
                  {op.tool === "checksum"
                    ? op.algorithm
                    : op.tool === "convert"
                      ? op.format.toUpperCase()
                      : ""}
                </small>
              </div>
              <span className={job.status}>
                {job.status} {active(job) && job.progress + "%"}
              </span>
              {active(job) && (
                <button title="Cancel" onClick={() => cancel(job.id)}>
                  <X />
                </button>
              )}
              {!history && ["Failed", "Cancelled"].includes(job.status) && (
                <button className="link" onClick={() => retry(job)}>
                  <RotateCcw />
                  Retry
                </button>
              )}
            </div>
            {active(job) && <progress value={job.progress} max={100} />}
            {job.error && <p className="Failed">{job.error}</p>}
            {job.output && <Result job={job} />}
          </article>
        )
      })}
    </>
  )
}
