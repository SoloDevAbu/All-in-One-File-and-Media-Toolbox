import { invoke } from "@tauri-apps/api/core"
import type { Draft } from "./batch/Studio"
import { reusable } from "./batch/store"
import { paused, setPaused, totals, moved, failedJobs } from "./jobs"
import { memo, useRef, useState, useSyncExternalStore } from "react"
import { useVirtualizer } from "@tanstack/react-virtual"
import { ListVideo, Check, Copy, RotateCcw, X } from "lucide-react"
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
      {["image", "media", "pdf", "document", "archive", "workflow"].includes(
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
          aria-label="Current password"
          placeholder="Current password"
          type="password"
          autoComplete="off"
        />
        {op.edit.mode === "protect" && (
          <input
            name="next"
            aria-label="New password"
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
  browse,
  cancel,
  retry,
  clear,
  review,
  fail,
}: {
  browse: () => void
  review: (d: Draft) => void
  fail: (reason: unknown) => void
  cancel: (id: number) => void
  retry: (job: Job) => void
  clear: () => void
}) {
  useSyncExternalStore(subscribe, jobVersion)
  const scroll = useRef<HTMLDivElement>(null)
  const count = jobLength()
  const rows = useVirtualizer({
    count,
    getScrollElement: () => scroll.current,
    estimateSize: () => 130,
    overscan: 4,
  })
  const control = (request: unknown, done: () => void = () => {}) =>
    invoke("automation", { request }).then(done).catch(fail)
  const settings = reusable
  const retryOne = (job: Job) => {
    if (job.options.operation.tool !== "workflow") return retry(job)
    const plan = settings(job)
    if (!plan)
      return fail("This workflow is no longer available in this session")
    const grouped = plan.steps.some(
      (s) =>
        (s.kind === "archive" && s.format !== "gz") ||
        (s.kind === "pdf" && ["merge", "images"].includes(s.mode)) ||
        (s.kind === "media" && s.merge),
    )
    review({
      plan,
      name: "Retry settings",
      paths: grouped ? undefined : [job.source],
    })
  }
  const done = totals.completed + totals.failed + totals.cancelled
  const speed = totals.duration > 0 ? (done * 1000) / totals.duration : 0
  if (!count && !paused)
    return (
      <div className="empty">
        <ListVideo />
        <h2>Your queue is empty.</h2>
        <p>Start a job to track progress and review results here.</p>
        <button className="secondary" onClick={browse}>
          Browse tools
        </button>
      </div>
    )
  return (
    <>
      <>
        <section className="panel queueTools">
          <div className="row">
            <strong>
              {paused ? "Paused after active jobs" : "Session progress"}
            </strong>
            <small className="push">
              {done} / {count} finished · {totals.failed} failed ·{" "}
              {totals.cancelled} cancelled
            </small>
          </div>
          <progress
            max={Math.max(1, count * 100)}
            value={isDraining() ? undefined : totals.progress}
            aria-label="Session progress"
          />
          <div className="row">
            <small>
              {(totals.duration / 1000).toFixed(1)}s processing ·{" "}
              {speed.toFixed(1)} jobs/s per worker{" "}
              {speed > 0 && jobCount() > 0 && !paused
                ? " · ~" + Math.ceil(jobCount() / speed) + "s serial estimate"
                : ""}
            </small>
            {totals.output > 0 && (
              <Difference from={totals.input} to={totals.output} />
            )}
          </div>
          <div className="row">
            <button
              className="link"
              onClick={() =>
                control({ kind: "pause", paused: !paused }, () =>
                  setPaused(!paused),
                )
              }
            >
              {paused ? "Resume queue" : "Pause queue"}
            </button>
            {!!jobCount() && (
              <button
                className="link"
                onClick={() => control({ kind: "cancelAll" })}
              >
                Cancel all
              </button>
            )}
            {totals.failed > 0 && (
              <button
                className="link"
                onClick={() => {
                  const list = failedJobs()
                  const job = list.find(
                    (j) => j.options.operation.tool === "workflow",
                  )
                  if (!job) return retryOne(list[0])
                  const recipe = settings(job)
                  if (!recipe) return fail("Reselect inputs and settings")
                  const group = list.filter((j) => j.batch === job.batch)
                  if (group.length === 1) return retryOne(job)
                  review({
                    name: "Failed items only",
                    plan: recipe,
                    paths: group.map((j) => j.source),
                  })
                }}
              >
                Review failed batch
              </button>
            )}
            <small className="push">Drag pending jobs · bottom first</small>
          </div>
        </section>
        <Summary />
        <Summary media />
      </>
      <div className="row">
        <small>Jobs in this session</small>
        {count > jobCount() && (
          <button className="link push" onClick={clear}>
            Clear finished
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
            const job = jobAt(row.index)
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
                <article
                  draggable={job.status === "Queued"}
                  onDragStart={(e) =>
                    e.dataTransfer.setData(
                      "application/x-queued",
                      String(job.id),
                    )
                  }
                  onDragOver={(e) => {
                    if (job.status === "Queued") e.preventDefault()
                  }}
                  onDrop={(e) => {
                    const id = Number(
                      e.dataTransfer.getData("application/x-queued"),
                    )
                    if (!id || job.status !== "Queued") return
                    e.preventDefault()
                    e.stopPropagation()
                    control({ kind: "reorder", id, before: job.id }, () =>
                      moved(id, job.id),
                    )
                  }}
                  className="panel job"
                  style={{ marginBottom: 0 }}
                >
                  <div className="row">
                    <div className="grow">
                      <strong title={displayPath(job.source)}>
                        {fileName(job.source)}
                      </strong>
                      <small>
                        {op.tool === "workflow"
                          ? "Workflow · " +
                            (job.status === "Running"
                              ? "step " +
                                Math.min(
                                  op.ticket.steps,
                                  Math.floor(
                                    (job.progress * op.ticket.steps) / 96,
                                  ) + 1,
                                ) +
                                " of "
                              : "") +
                            op.ticket.steps +
                            (job.status === "Running" ? "" : " steps")
                          : op.tool === "vision"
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
                    {["Failed", "Cancelled"].includes(job.status) && (
                      <Retry job={job} retry={retryOne} />
                    )}
                  </div>
                  {job.status === "Queued" && (
                    <button
                      className="link"
                      onClick={() => {
                        for (let n = count - 1; n >= 0; n--) {
                          const candidate = jobAt(n)
                          if (candidate.status === "Queued") {
                            if (candidate.id !== job.id)
                              control(
                                {
                                  kind: "reorder",
                                  id: job.id,
                                  before: candidate.id,
                                },
                                () => moved(job.id, candidate.id),
                              )
                            break
                          }
                        }
                      }}
                    >
                      Prioritize
                    </button>
                  )}
                  {active(job) && <progress value={job.progress} max={100} />}
                  {job.error && <p className="Failed">{job.error}</p>}
                  {job.output && <Result job={job} />}
                  {!active(job) && settings(job) && (
                    <button
                      className="link"
                      onClick={() =>
                        review({ plan: settings(job)!, name: "My preset" })
                      }
                    >
                      Use settings in workflow
                    </button>
                  )}
                </article>
              </div>
            )
          })}
        </div>
      </div>
    </>
  )
}
