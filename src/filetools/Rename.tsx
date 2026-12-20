import { useEffect, useMemo, useState } from "react"
import { invoke } from "@tauri-apps/api/core"
import {
  ArrowDown,
  ArrowUp,
  ArrowRight,
  Plus,
  Trash2,
  Undo2,
  Files,
} from "lucide-react"
import { Button } from "@/components/ui/button"
import { desktop, displayPath } from "../model"
import { Layout, Summary, Table, Sources, type Inputs } from "./Common"
const kinds = {
  prefix: "Add prefix",
  suffix: "Add suffix",
  replace: "Find and replace",
  remove: "Remove text",
  characters: "Remove characters",
  number: "Sequence",
  upper: "Uppercase",
  lower: "Lowercase",
  title: "Title Case",
  sentence: "Sentence case",
  snake: "snake_case",
  kebab: "kebab-case",
  camel: "camelCase",
  date: "Modified date",
  timestamp: "Modified timestamp",
  extension: "Change extension",
  regex: "Regular expression",
  template: "Custom template",
}
type Kind = keyof typeof kinds
const rule = (kind: Kind) => ({
  kind,
  text: kind === "number" ? "-" : kind === "template" ? "{name}_{n}" : "",
  replacement: "",
  start: 1,
  step: 1,
  pad: 3,
})
type Rule = ReturnType<typeof rule>
type Plan = [string, number, number]
type History = [string, number, boolean]
type Row = { path: string; before: string; after: string; error: string }
export default function Rename(p: Inputs & { queued: () => void }) {
  const paths = useMemo(
    () => p.files.filter((f) => f.selected).map((f) => f.path),
    [p.files],
  )
  const [sort, order] = useState("name")
  const [rules, set] = useState([rule("number")])
  const [stack, push] = useState<Rule[][]>([])
  const [plan, preview] = useState<Plan | null>(null)
  const [history, remember] = useState<History | null>(null)
  const [confirm, ask] = useState<"apply" | "undo" | null>(null)
  const [error, fail] = useState("")
  const [pending, lock] = useState(false)
  const [query, search] = useState("")
  const [errors, filter] = useState(false)
  const [offset, page] = useState(0)
  const [rows, show] = useState<Row[]>([])
  const [count, total] = useState(0)
  function update(next: Rule[]) {
    push((v) => [...v.slice(-39), rules])
    set(next)
  }
  function edit(i: number, values: Partial<Rule>) {
    update(rules.map((r, j) => (i === j ? { ...r, ...values } : r)))
  }
  function move(i: number, to: number) {
    const a = rules.slice()
    a.splice(to, 0, ...a.splice(i, 1))
    update(a)
  }
  useEffect(() => {
    if (desktop)
      invoke<History | null>("rename_history")
        .then(remember)
        .catch((e) => fail(String(e)))
    return () => {
      if (desktop) void invoke("stop_file_view")
    }
  }, [])
  useEffect(() => {
    let live = true
    ask(null)
    preview(null)
    show([])
    fail("")
    page(0)
    if (!desktop || p.busy || !paths.length) return
    const timer = setTimeout(
      () =>
        invoke<Plan>("rename_preview", { paths, rules, sort })
          .then((v) => {
            if (live) preview(v)
          })
          .catch((e) => {
            if (live) fail(String(e))
          }),
      220,
    )
    return () => {
      live = false
      clearTimeout(timer)
    }
  }, [paths, rules, sort, p.busy])
  useEffect(() => {
    if (!plan) return
    let live = true
    const timer = setTimeout(
      () =>
        invoke<[number, Row[]]>("rename_page", {
          id: plan[0],
          offset,
          query,
          errors,
        })
          .then(([n, rs]) => {
            if (live) {
              total(n)
              show(rs)
            }
          })
          .catch((e) => {
            if (live) fail(String(e))
          }),
      80,
    )
    return () => {
      live = false
      clearTimeout(timer)
    }
  }, [plan, offset, query, errors])
  async function commit() {
    const undo = confirm === "undo",
      id = undo ? history?.[0] : plan?.[0]
    if (!confirm || !id || pending) return
    lock(true)
    try {
      await invoke("rename_commit", { id, undo })
      p.queued()
    } catch (e) {
      fail(String(e))
      lock(false)
      ask(null)
      preview(null)
    }
  }
  const undoLabel = history?.[2]
    ? "Undo last rename"
    : "Recover interrupted rename"
  return (
    <Layout
      summary={
        <Summary
          icon={<Files />}
          title={
            plan
              ? `${plan[1]} change${plan[1] === 1 ? "" : "s"} · ${plan[2]} conflict${plan[2] === 1 ? "" : "s"}`
              : "Preview before renaming"
          }
        >
          Rules run from top to bottom. The preview uses the selected files and
          their original folders.
        </Summary>
      }
      tools={
        <>
          <div className="row">
            <h2>Rename rules</h2>
            <button
              className="link push"
              disabled={!stack.length}
              onClick={() => {
                set(stack.at(-1)!)
                push(stack.slice(0, -1))
              }}
            >
              <Undo2 />
              Undo
            </button>
            <button className="link" onClick={() => update([rule("number")])}>
              Reset
            </button>
          </div>
          <label>
            Order before numbering
            <select value={sort} onChange={(e) => order(e.target.value)}>
              <option value="name">Filename · A to Z</option>
              <option value="reverse">Filename · Z to A</option>
              <option value="path">Folder and filename</option>
            </select>
          </label>
          {rules.map((r, i) => (
            <div className="ft-rule" key={i}>
              <div className="row">
                <strong>{i + 1}</strong>
                <button
                  title="Move up"
                  disabled={!i}
                  onClick={() => move(i, i - 1)}
                  className="push"
                >
                  <ArrowUp />
                </button>
                <button
                  title="Move down"
                  disabled={i === rules.length - 1}
                  onClick={() => move(i, i + 1)}
                >
                  <ArrowDown />
                </button>
                <button
                  title="Delete rule"
                  disabled={rules.length === 1}
                  onClick={() => update(rules.filter((_, j) => j !== i))}
                >
                  <Trash2 />
                </button>
              </div>
              <select
                aria-label={"Rule " + (i + 1)}
                value={r.kind}
                onChange={(e) => edit(i, rule(e.target.value as Kind))}
              >
                {Object.entries(kinds).map(([key, label]) => (
                  <option value={key} key={key}>
                    {label}
                  </option>
                ))}
              </select>
              {[
                "prefix",
                "suffix",
                "remove",
                "characters",
                "number",
                "regex",
                "replace",
                "template",
                "extension",
              ].includes(r.kind) && (
                <input
                  aria-label={"Rule " + (i + 1) + " text"}
                  maxLength={256}
                  placeholder={
                    r.kind === "extension"
                      ? "Blank removes extension"
                      : r.kind === "number"
                        ? "Separator"
                        : "Text or pattern"
                  }
                  value={r.text}
                  onChange={(e) => edit(i, { text: e.target.value })}
                />
              )}
              {["regex", "replace"].includes(r.kind) && (
                <input
                  aria-label="Replace with"
                  placeholder="Replace with"
                  value={r.replacement}
                  onChange={(e) => edit(i, { replacement: e.target.value })}
                />
              )}
              {r.kind === "template" && (
                <small>{"{name} · {original} · {n} · {date} · {time}"}</small>
              )}
              {["number", "template"].includes(r.kind) && (
                <div className="ft-num">
                  {(["start", "step", "pad"] as const).map((k, j) => (
                    <label key={k}>
                      {["Start", "Step", "Padding"][j]}
                      <input
                        type="number"
                        min={k === "pad" ? 0 : undefined}
                        max={k === "pad" ? 18 : undefined}
                        value={r[k]}
                        onChange={(e) =>
                          edit(i, { [k]: Number(e.target.value) })
                        }
                      />
                    </label>
                  ))}
                </div>
              )}
            </div>
          ))}
          <button
            className="secondary"
            disabled={rules.length >= 32}
            onClick={() => update([...rules, rule("prefix")])}
          >
            <Plus />
            Add rule
          </button>
          <small>
            Dates use UTC. Changing an extension does not convert a file.
          </small>
          {error && <p role="alert">{error}</p>}
          {confirm ? (
            <section
              className="ft-rule"
              role="alertdialog"
              aria-label="Confirm changes"
            >
              <strong>
                {confirm === "undo"
                  ? undoLabel
                  : "Rename " + plan?.[1] + " files in place"}
                ?
              </strong>
              <small>
                {confirm === "apply"
                  ? "This replaces the previous undo record. File contents stay unchanged."
                  : "Restore the original filenames. Changed files stop recovery."}
              </small>
              <Button disabled={pending} onClick={() => void commit()}>
                Confirm {confirm === "undo" ? "restore" : "rename"}
              </Button>
              <button disabled={pending} onClick={() => ask(null)}>
                Cancel
              </button>
            </section>
          ) : (
            <>
              <Button
                className="ft-action"
                disabled={
                  !plan?.[1] || !!plan[2] || p.busy || history?.[2] === false
                }
                onClick={() => ask("apply")}
              >
                Review changes
              </Button>
              {history && (
                <button className="link" onClick={() => ask("undo")}>
                  {undoLabel} · {history[1]}
                </button>
              )}
            </>
          )}
        </>
      }
    >
      <Sources {...p} />
      <section className="panel ft-block">
        <div className="row">
          <h3>Filename preview</h3>
          <label className="row push">
            <input
              type="checkbox"
              checked={errors}
              onChange={(e) => {
                filter(e.target.checked)
                page(0)
              }}
            />
            Conflicts only
          </label>
        </div>
        <input
          aria-label="Filter filenames"
          type="search"
          placeholder="Search original or proposed name…"
          value={query}
          onChange={(e) => {
            search(e.target.value)
            page(0)
          }}
        />
        {!plan ? (
          <small role="status">
            {paths.length && desktop && !error
              ? "Checking names…"
              : "Select local files to compare names."}
          </small>
        ) : (
          <>
            <Table
              count={rows.length}
              key={offset}
              row={(i) => {
                const r = rows[i]
                return (
                  <>
                    <button
                      className="link"
                      title="Exclude from rename"
                      onClick={() => p.toggle(r.path)}
                    >
                      −
                    </button>
                    <span title={displayPath(r.path)}>{r.before}</span>
                    <ArrowRight />
                    <span
                      className={r.error ? "ft-warn" : ""}
                      title={r.error || r.after}
                    >
                      {r.after || r.error}
                      {r.after && r.error && <small>{r.error}</small>}
                    </span>
                  </>
                )
              }}
            />
            <div className="row">
              <small>
                {count
                  ? offset + 1 + "–" + (offset + rows.length) + " of " + count
                  : "No matches"}
              </small>
              {count > 128 && (
                <>
                  <button
                    className="link push"
                    disabled={!offset}
                    onClick={() => page(offset - 128)}
                  >
                    Previous
                  </button>
                  <button
                    className="link"
                    disabled={offset + 128 >= count}
                    onClick={() => page(offset + 128)}
                  >
                    Next
                  </button>
                </>
              )}
            </div>
          </>
        )}
      </section>
    </Layout>
  )
}
