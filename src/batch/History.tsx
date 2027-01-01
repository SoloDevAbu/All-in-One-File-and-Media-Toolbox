import { useEffect, useState } from "react"
import {
  History as HistoryIcon,
  FolderOpen,
  FileSearch,
  Star,
  Trash2,
} from "lucide-react"
import { invoke } from "@tauri-apps/api/core"
import { desktop, fileName, displayPath, size } from "../model"
import {
  readPage,
  record,
  erase,
  retention,
  favorite,
  save,
  type Entry,
  type Query,
} from "./store"
import type { Draft } from "./Studio"
export default function History({
  apply,
  fail,
}: {
  apply: (draft: Draft) => void
  fail: (e: unknown) => void
}) {
  const [page, set] = useState<{ rows: Entry[]; more: boolean }>({
    rows: [],
    more: false,
  })
  const [query, filter] = useState<Query>({ q: "", oldest: false, status: "" })
  const [stack, turn] = useState<number[]>([])
  const [n, refresh] = useState(0)
  const [limit, change] = useState(retention)
  const [note, notify] = useState("")
  const reload = () => refresh((i) => i + 1)
  function patch(part: Partial<Query>) {
    filter({ ...query, ...part })
    turn([])
  }
  useEffect(() => {
    let timer: number | undefined
    const schedule = () => {
      timer ??= window.setTimeout(() => {
        timer = undefined
        reload()
      }, 250)
    }
    window.addEventListener("history-written", schedule)
    return () => {
      window.removeEventListener("history-written", schedule)
      clearTimeout(timer)
    }
  }, [])
  useEffect(() => {
    const controller = new AbortController()
    const t = setTimeout(
      () => {
        readPage({ ...query, after: stack.at(-1) }, controller.signal)
          .then((r) => {
            if (!controller.signal.aborted) {
              if (!r.rows.length && stack.length)
                turn((old) => old.slice(0, -1))
              else set(r)
            }
          })
          .catch(fail)
      },
      query.q ? 45 : 0,
    )
    return () => {
      controller.abort()
      clearTimeout(t)
    }
  }, [query, stack, n])
  function reveal(path: string, select: boolean) {
    invoke("automation", { request: { kind: "reveal", path, select } }).catch(
      fail,
    )
  }
  return (
    <>
      <div className="flowBar row">
        <input
          type="search"
          aria-label="Search history"
          placeholder="Search words or extensions…"
          value={query.q}
          onChange={(e) => patch({ q: e.target.value })}
        />
        <select
          aria-label="Status"
          value={query.status}
          onChange={(e) => patch({ status: e.target.value })}
        >
          {["", "Completed", "Failed", "Cancelled"].map((x) => (
            <option value={x} key={x}>
              {x || "All statuses"}
            </option>
          ))}
        </select>
        <button
          className="secondary"
          onClick={() => patch({ oldest: !query.oldest })}
        >
          {query.oldest ? "Oldest first" : "Newest first"}
        </button>
        <label>
          Keep{" "}
          <select
            aria-label="History retention"
            value={limit}
            onChange={(e) => {
              const v = Number(e.target.value)
              if (
                v &&
                (!limit || v < limit) &&
                !confirm(
                  "Remove records beyond this limit? Processed files are never deleted.",
                )
              )
                return
              localStorage.setItem("history.limit", String(v))
              change(v)
              void record([]).then(reload).catch(fail)
            }}
          >
            {[1000, 10000, 100000, 0].map((x) => (
              <option value={x} key={x}>
                {x ? x.toLocaleString() : "History off"}
              </option>
            ))}
          </select>
        </label>
        <button
          className="link"
          onClick={() => {
            if (
              confirm("Clear history? This leaves all processed files intact.")
            )
              void erase()
                .then(() => patch({ batch: undefined }))
                .catch(fail)
          }}
        >
          Clear history
        </button>
      </div>
      {query.batch && (
        <button className="link" onClick={() => patch({ batch: undefined })}>
          ← All batches
        </button>
      )}
      <small>
        {limit
          ? "History includes local file paths."
          : "New history is off. Previous records remain until cleared."}{" "}
        Search uses complete words and file extensions. Reuse always requires
        selected inputs.
      </small>
      {note && <p role="status">{note}</p>}
      <div className="flowHistory">
        {page.rows.map((r) => (
          <article className="panel" key={r.id}>
            <div className="row">
              <strong className="grow" title={displayPath(r.source)}>
                {fileName(r.source)}
              </strong>
              <span className={r.status}>{r.status}</span>
              <button
                title="Delete record"
                onClick={() => void erase(r).then(reload).catch(fail)}
              >
                <Trash2 />
              </button>
            </div>
            <small>
              {new Date(r.date).toLocaleString()} ·{" "}
              {r.duration
                ? (r.duration / 1000).toFixed(2) + "s"
                : "Duration unavailable"}{" "}
              · {r.tool}
            </small>
            {r.path && (
              <div className="row">
                <span className="grow" title={displayPath(r.path)}>
                  {fileName(r.path)} · {size(r.input)} → {size(r.output)} ·{" "}
                  {size(Math.abs(r.input - r.output))}{" "}
                  {r.input >= r.output ? "saved" : "larger"}
                </span>
                {desktop && (
                  <>
                    <button
                      title="Open output folder"
                      onClick={() => reveal(r.path!, false)}
                    >
                      <FolderOpen />
                    </button>
                    <button
                      title="Reveal output"
                      onClick={() => reveal(r.path!, true)}
                    >
                      <FileSearch />
                    </button>
                  </>
                )}
              </div>
            )}
            <div className="row">
              <button
                className="link"
                onClick={() => patch({ batch: r.batch, q: "", status: "" })}
              >
                Show batch
              </button>
              {r.recipe && (
                <>
                  <button
                    className="link"
                    onClick={() =>
                      apply({
                        plan: r.recipe!,
                        name: "Reused settings",
                        paths: r.status === "Failed" ? [r.source] : undefined,
                      })
                    }
                  >
                    {r.status === "Failed" ? "Review retry" : "Reuse settings"}
                  </button>
                  <button
                    title="Favorite settings"
                    onClick={() =>
                      void save(
                        favorite(
                          "Saved " +
                            new Date(r.date).toISOString().slice(0, 10),
                          r.recipe!,
                        ),
                      )
                        .then(() => notify("Added to favorite presets"))
                        .catch(fail)
                    }
                  >
                    <Star />
                  </button>
                </>
              )}
            </div>
            {!r.recipe && (
              <small>
                To repeat, open the tool and reselect private or file-specific
                options.
              </small>
            )}
            {r.recipe && (
              <details>
                <summary>Processing settings</summary>
                <pre>{JSON.stringify(r.recipe, null, 2)}</pre>
              </details>
            )}
          </article>
        ))}
        {!page.rows.length && (
          <div className="empty">
            <HistoryIcon />
            {query.q || query.status ? (
              <>
                <h3>No matching records.</h3>
                <button
                  className="secondary"
                  onClick={() => patch({ q: "", status: "" })}
                >
                  Clear filters
                </button>
              </>
            ) : (
              <>
                <h3>No processing history yet.</h3>
                <p>
                  {limit
                    ? "Finished jobs will appear here on this device."
                    : "Change the retention limit to save future jobs."}
                </p>
              </>
            )}
          </div>
        )}
      </div>
      {(page.more || stack.length > 0) && (
        <div className="row">
          <button
            className="link"
            disabled={!stack.length}
            onClick={() => turn(stack.slice(0, -1))}
          >
            Previous
          </button>
          <small>Page {stack.length + 1}</small>
          <button
            className="link"
            disabled={!page.more}
            onClick={() => turn([...stack, page.rows.at(-1)!.id])}
          >
            Next
          </button>
        </div>
      )}
    </>
  )
}
