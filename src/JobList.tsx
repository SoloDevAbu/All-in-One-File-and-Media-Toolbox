import { memo, useRef, useState, useSyncExternalStore } from "react"
import { useVirtualizer } from "@tanstack/react-virtual"
import { Check, Copy, RotateCcw, X } from "lucide-react"
import { savings } from "./images/recipe"
import {
  active,
  size,
  fileName,
  displayPath,
  type Info,
  type Job,
} from "./model"
import { tools } from "./catalog"
import {
  subscribe,
  jobCount,
  jobVersion,
  jobHistory,
  jobAt,
  jobLength,
  hasFailures,
  imageSummary,
  mediaSummary,
  remaining,
  isDraining,
} from "./jobs"
function Difference({ from, to }: { from: number; to: number }) {
  const change = savings(from, to)
  return (
    <small>
      {size(from)} → {size(to)} · {size(Math.abs(change.difference))} (
      {change.percent.toFixed(1)}%){" "}
      {change.difference >= 0 ? "saved" : "larger"}
    </small>
  )
}
function Summary({ media = false }: { media?: boolean }) {
  const totals = media ? mediaSummary() : imageSummary()
  if (!totals.count) return null
  return (
    <section
      className={media ? "panel mediaTotals imageTotals" : "panel imageTotals"}
    >
      <div className="row">
        <strong>{media ? "Media" : "Image"} processing</strong>
        <small className="push">
          {totals.completed} completed · {totals.failed} failed ·{" "}
          {totals.cancelled} cancelled
        </small>
      </div>
      <progress
        aria-label={media ? "Overall media progress" : "Overall image progress"}
        max={totals.count * 100}
        value={isDraining() ? undefined : totals.progress}
      />
      {!!totals.completed && (
        <Difference from={totals.input} to={totals.output} />
      )}
    </section>
  )
}
const Result = memo(function Result({ job }: { job: Job }) {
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
      {["image", "media", "pdf", "document", "archive"].includes(
        job.options.operation.tool,
      ) && (
        <Difference
          from={job.output?.input_bytes ?? 0}
          to={job.output?.output_bytes ?? 0}
        />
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
})
function Retry({ job, retry }: { job: Job; retry: (job: Job) => void }) {
  const op = job.options.operation
  const [show, set] = useState(false)
  if (
    op.tool === "vision" ||
    op.tool === "archive" ||
    op.tool === "rename" ||
    op.tool === "metadata"
  )
    return (
      <button className="link" onClick={() => retry(job)}>
        Review and retry
      </button>
    )
  if (
    op.tool === "pdf" &&
    (op.edit.mode === "protect" ||
      op.edit.mode === "unlock" ||
      op.edit.allowPlain ||
      /password/i.test(job.error ?? ""))
  ) {
    return show ? (
      <form
        onSubmit={(event) => {
          event.preventDefault()
          const data = new FormData(event.currentTarget)
          retry({
            ...job,
            options: {
              ...job.options,
              operation: {
                ...op,
                edit: {
                  ...op.edit,
                  password: String(data.get("current") ?? ""),
                  newPassword: String(data.get("next") ?? ""),
                },
              },
            },
          })
          set(false)
        }}
      >
        <input
          name="current"
          placeholder="Current password"
          type="password"
          autoComplete="off"
        />
        {op.edit.mode === "protect" && (
          <input
            name="next"
            placeholder="New password"
            type="password"
            autoComplete="new-password"
            required
          />
        )}
        <button className="link">Submit retry</button>
      </form>
    ) : (
      <button className="link" onClick={() => set(true)}>
        Retry with password
      </button>
    )
  }
  return (
    <button className="link" onClick={() => retry(job)}>
      <RotateCcw /> Retry
    </button>
  )
}
export default function Jobs({
  cancel,
  retry,
  clear,
  history,
}: {
  cancel: (id: number) => void
  retry: (job: Job) => void
  clear: () => void
  history: boolean
}) {
  useSyncExternalStore(subscribe, jobVersion)
  const scroll = useRef<HTMLDivElement>(null)
  const count = history ? jobHistory().length : jobLength()
  const rows = useVirtualizer({
    count,
    getScrollElement: () => scroll.current,
    estimateSize: () => 130,
    overscan: 4,
  })
  if (!count)
    return (
      <div className="empty">
        {history ? "No processing history yet." : "Your queue is empty."}
      </div>
    )
  return (
    <>
      {!history && (
        <>
          <Summary />
          <Summary media />
        </>
      )}
      <div className="row">
        <small>
          {history
            ? "Last 50 finished jobs on this device"
            : "Jobs in this session"}
        </small>
        {(history || count > jobCount()) && (
          <button className="link push" onClick={clear}>
            {history ? "Clear history" : "Clear finished"}
          </button>
        )}
      </div>
      <div
        className="jobsList"
        ref={scroll}
        data-count={count}
        data-failed={hasFailures()}
        aria-busy={isDraining()}
      >
        <div style={{ height: rows.getTotalSize(), position: "relative" }}>
          {rows.getVirtualItems().map((row) => {
            const job = history ? jobHistory()[row.index] : jobAt(row.index)
            const op = job.options.operation
            return (
              <div
                key={job.id}
                data-index={row.index}
                ref={rows.measureElement}
                style={{
                  position: "absolute",
                  top: 0,
                  left: 0,
                  width: "100%",
                  transform: "translateY(" + row.start + "px)",
                  paddingBottom: 16,
                }}
              >
                <article className="panel job" style={{ marginBottom: 0 }}>
                  <div className="row">
                    <div className="grow">
                      <strong>{fileName(job.source)}</strong>
                      <small>
                        {op.tool === "vision"
                          ? ["fast", "best"].includes(op.edit.model)
                            ? "Text Recognition"
                            : "Background Remover"
                          : op.tool === "document"
                            ? "Document · " + op.edit.format.toUpperCase()
                            : op.tool === "pdf"
                              ? "PDF · " + op.edit.mode
                              : op.tool === "media"
                                ? "Media export · " +
                                  op.edit.format.toUpperCase()
                                : op.tool === "image"
                                  ? "Image export · " +
                                    op.edit.format.toUpperCase()
                                  : tools.find((t) => t.id === op.tool)
                                      ?.title}{" "}
                        {op.tool === "checksum"
                          ? op.algorithm
                          : op.tool === "convert"
                            ? op.format.toUpperCase()
                            : ""}
                      </small>
                    </div>
                    <span className={job.status}>
                      {job.status}{" "}
                      {active(job) && job.progress + "%" + remaining(job)}
                    </span>
                    {active(job) && (
                      <button title="Cancel" onClick={() => cancel(job.id)}>
                        <X />
                      </button>
                    )}
                    {!history &&
                      ["Failed", "Cancelled"].includes(job.status) && (
                        <Retry job={job} retry={retry} />
                      )}
                  </div>
                  {active(job) && <progress value={job.progress} max={100} />}
                  {job.error && <p className="Failed">{job.error}</p>}
                  {job.output && <Result job={job} />}
                </article>
              </div>
            )
          })}
        </div>
      </div>
    </>
  )
}
