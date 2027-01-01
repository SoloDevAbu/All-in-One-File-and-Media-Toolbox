import { useEffect, useState } from "react"
import {
  Star,
  Copy,
  Trash2,
  Download,
  Upload,
  ArrowRight,
  Pencil,
} from "lucide-react"
import { invoke } from "@tauri-apps/api/core"
import { desktop } from "../model"
import { builtins, parsePreset, portable, titles, type Plan } from "./plan"
import { favorite, presets, save, type Preset } from "./store"
import type { Draft } from "./Studio"
const builtin = () =>
  Object.entries(builtins).map(([name, plan]) => ({
    name,
    plan,
    id: "base-" + name,
    recent: 0,
    favorite: false,
  }))
export async function initialize() {
  if (!localStorage.getItem("presets.v1")) {
    const existing = new Set((await presets()).map((p) => p.id))
    await Promise.all(
      builtin()
        .filter((x) => !existing.has(x.id))
        .map((p) => save(p)),
    )
    localStorage.setItem("presets.v1", "1")
  }
  return presets()
}
export default function Library({
  apply,
  fail,
}: {
  apply: (p: Draft) => void
  fail: (e: unknown) => void
}) {
  const [items, set] = useState<Preset[]>([]),
    [q, search] = useState(""),
    [cat, filter] = useState("All")
  function load() {
    initialize().then(set).catch(fail)
  }
  useEffect(load, [])
  async function update(p: Preset, remove = false) {
    await save(p, remove)
    set(await presets())
  }
  async function output(p: Preset) {
    const data = JSON.stringify(portable(p.plan, p.name), null, 2)
    if (desktop)
      return invoke("automation", {
        request: { kind: "export", name: p.name, plan: p.plan },
      })
    const url = URL.createObjectURL(
      new Blob([data], { type: "application/json" }),
    )
    const a = document.createElement("a")
    a.href = url
    a.download = "toolbox-preset.json"
    a.click()
    setTimeout(() => URL.revokeObjectURL(url), 500)
  }
  async function read(f: File) {
    if (f.size > 32768) throw Error("Preset exceeds 32 KiB")
    const imported = parsePreset(await f.text())
    await update({ ...favorite(imported.name, imported.plan), favorite: false })
  }
  const shown = items
    .filter(
      (p) =>
        (cat === "All" ||
          (cat === "Favorites" && p.favorite) ||
          (cat === "Recent" && p.recent) ||
          (cat === "Workflows" && p.plan.steps.length > 1) ||
          p.plan.steps.some((s) => s.kind === cat)) &&
        [p.name, ...p.plan.steps.map((s) => titles[s.kind])]
          .join(" ")
          .toLowerCase()
          .includes(q.toLowerCase()),
    )
    .sort((a, b) =>
      cat === "Recent"
        ? b.recent - a.recent
        : Number(b.favorite) - Number(a.favorite) ||
          a.name.localeCompare(b.name),
    )
  return (
    <>
      <div className="row flowBar">
        <input
          type="search"
          aria-label="Search presets"
          placeholder="Search presets…"
          value={q}
          onChange={(e) => search(e.target.value)}
        />
        <select
          aria-label="Preset category"
          value={cat}
          onChange={(e) => filter(e.target.value)}
        >
          {[
            "All",
            "Favorites",
            "Recent",
            "Workflows",
            ...Object.keys(titles),
          ].map((k) => (
            <option key={k} value={k}>
              {titles[k as keyof typeof titles] ?? k}
            </option>
          ))}
        </select>
        <label className="secondary">
          <Upload /> Import JSON
          <input
            className="sr-only"
            type="file"
            accept=".json"
            onChange={(e) => {
              const file = e.target.files?.[0]
              e.target.value = ""
              if (file) void read(file).catch(fail)
            }}
          />
        </label>
        <button
          className="link"
          onClick={() => {
            if (
              confirm(
                "Restore the original built-in presets? Custom presets are kept.",
              )
            )
              void Promise.all(builtin().map((p) => save(p)))
                .then(load)
                .catch(fail)
          }}
        >
          Restore built-ins
        </button>
      </div>
      <div className="presetGrid">
        {shown.map((p) => (
          <article className="panel" key={p.id}>
            <div className="row">
              <span className="flowPill">
                {p.plan.steps.length === 1
                  ? "Single tool"
                  : p.plan.steps.length + " steps"}
              </span>
              <button
                className="push"
                title={p.favorite ? "Unfavorite" : "Favorite"}
                onClick={() =>
                  void update({ ...p, favorite: !p.favorite }).catch(fail)
                }
              >
                <Star fill={p.favorite ? "currentColor" : "none"} />
              </button>
            </div>
            <h3>{p.name}</h3>
            <small>{p.plan.steps.map((s) => titles[s.kind]).join(" → ")}</small>
            <div className="row">
              <button
                className="link"
                onClick={() => {
                  void save({ ...p, recent: Date.now() }).catch(fail)
                  apply({ plan: p.plan, name: p.name, id: p.id })
                }}
              >
                Apply <ArrowRight />
              </button>
              <button
                title="Edit or rename"
                className="push"
                onClick={() => apply({ plan: p.plan, name: p.name, id: p.id })}
              >
                <Pencil />
              </button>
              <button
                title="Duplicate preset"
                onClick={() =>
                  void update({
                    ...p,
                    name: p.name + " copy",
                    id: crypto.randomUUID(),
                    recent: 0,
                  }).catch(fail)
                }
              >
                <Copy />
              </button>
              <button
                title="Export JSON"
                onClick={() => void output(p).catch(fail)}
              >
                <Download />
              </button>
              <button
                title="Delete preset"
                onClick={() => {
                  if (confirm("Delete " + p.name + "?"))
                    void update(p, true).catch(fail)
                }}
              >
                <Trash2 />
              </button>
            </div>
          </article>
        ))}
      </div>
      {!shown.length && (
        <div className="empty">
          <h3>No matching presets.</h3>
          <button
            className="secondary"
            onClick={() => {
              search("")
              filter("All")
            }}
          >
            Clear filters
          </button>
        </div>
      )}
    </>
  )
}
