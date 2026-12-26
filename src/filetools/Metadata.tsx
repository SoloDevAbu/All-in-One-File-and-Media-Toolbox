import SaveSettings from "../batch/SaveSettings"
import { useEffect, useState } from "react"
import { invoke } from "@tauri-apps/api/core"
import { Tags, ShieldCheck, FileJson, ArrowRight } from "lucide-react"
import { Button } from "@/components/ui/button"
import { desktop, size } from "../model"
import { Destination } from "../Workspace"
import {
  Layout,
  Summary,
  Sources,
  Table,
  Tabs,
  type StudioProps,
} from "./Common"
type Fields = Record<string, string>
type Report = {
  groups: Record<string, Fields>
  fields: Fields
  editable: string[]
  note: string
}
export type MetadataEdit = {
  action: "edit" | "clear" | "json"
  set: Fields
  remove: string[]
}
type Mode = "inspect" | "edit" | "clean"
const labels: Fields = {
  latitude: "GPS latitude",
  longitude: "GPS longitude",
  date: "Date / timestamp",
  gps: "GPS location",
  device: "Camera & device",
  personal: "Author & personal",
}
const label = (s: string) =>
  labels[s] ?? s.slice(0, 1).toUpperCase() + s.slice(1)
export default function Metadata(
  p: StudioProps & { clean: boolean; submit: (edit: MetadataEdit) => void },
) {
  const files = p.files.filter((f) => f.selected)
  const [mode, change] = useState<Mode>(p.clean ? "clean" : "inspect")
  const [index, focus] = useState(0)
  const file = files[Math.min(index, files.length - 1)]
  const [view, receive] = useState<Report>()
  const [error, fail] = useState("")
  const [query, search] = useState("")
  const [fields, update] = useState<Fields>({})
  const [removed, remove] = useState<string[]>([])
  const [all, clear] = useState(true)
  const [group, filter] = useState("")
  const path = file?.path
  useEffect(() => {
    fail("")
    receive(undefined)
    filter("")
    update({})
    remove([])
    clear(true)
    if (!desktop || !path) return
    let live = true
    const t = setTimeout(
      () =>
        invoke<Report>("metadata_view", { path })
          .then((r) => {
            if (live) receive(r)
          })
          .catch((e) => {
            if (live) fail(String(e))
          }),
      120,
    )
    return () => {
      live = false
      clearTimeout(t)
      void invoke("stop_file_view")
    }
  }, [path])
  const groups = view?.groups ?? {}
  const items = Object.entries(groups)
    .flatMap(([g, v]) =>
      Object.entries(v).map(([k, value]) => ({ g, k, value })),
    )
    .filter(
      ({ g, k, value }) =>
        (!group || group === g) &&
        (g + " " + k + " " + value)
          .toLowerCase()
          .includes(query.trim().toLowerCase()),
    )
  const editable = view?.editable ?? []
  const set = Object.fromEntries(
    Object.entries(fields).filter(([, v]) => v.trim()),
  )
  const edit: MetadataEdit =
    mode === "inspect"
      ? { action: "json", set: {}, remove: [] }
      : mode === "edit"
        ? { action: "edit", set, remove: [] }
        : {
            action: all ? "clear" : "edit",
            set: {},
            remove: all ? [] : removed,
          }
  const changeable =
    mode === "inspect" ||
    (editable.length > 0 &&
      (mode === "edit" ? !!Object.keys(set).length : all || removed.length > 0))
  const presets = [
    "personal",
    ...(editable.includes("latitude") ? ["gps", "device"] : []),
  ]
  const dirty = (key: string) =>
    all ||
    removed.includes(key) ||
    (removed.includes("personal") &&
      ["author", "artist", "copyright"].includes(key)) ||
    (removed.includes("gps") && ["latitude", "longitude"].includes(key))
  const compare = editable.filter((k) =>
    mode === "edit"
      ? k in set
      : mode === "clean" && dirty(k) && view?.fields[k],
  )
  return (
    <Layout
      summary={
        <Summary
          icon={<Tags />}
          title={file ? file.name : "Explore embedded information"}
        >
          {file
            ? size(file.size) + " · " + files.length + " selected"
            : "Choose a photo, recording, PDF or Office document."}
        </Summary>
      }
      tools={
        <>
          <Tabs<Mode>
            value={mode}
            onChange={change}
            items={{ inspect: "Inspect", edit: "Edit", clean: "Remove" }}
          />
          {mode === "inspect" ? (
            <>
              <h2>Metadata report</h2>
              <small>
                Export a JSON file for each selection. Reports can contain
                private information.
              </small>
            </>
          ) : (
            <>
              <h2>
                {mode === "edit" ? "Edit mapped fields" : "Privacy cleanup"}
              </h2>
              {!editable.length && (
                <small>
                  {view
                    ? "This file is read only."
                    : "Choose a supported file to see its controls."}
                </small>
              )}
              {mode === "edit" ? (
                <>
                  {editable.map((k) => (
                    <label key={k}>
                      {label(k)}
                      <input
                        maxLength={512}
                        value={fields[k] ?? ""}
                        placeholder={
                          view?.fields[k] ||
                          (k === "date"
                            ? "2026-06-01T12:00:00Z"
                            : "Leave unchanged")
                        }
                        onChange={(e) =>
                          update({ ...fields, [k]: e.target.value })
                        }
                      />
                    </label>
                  ))}
                  {editable.includes("latitude") && (
                    <small>
                      Use signed decimal degrees for both coordinates.
                    </small>
                  )}
                </>
              ) : (
                editable.length > 0 && (
                  <>
                    <label className="row">
                      <input
                        type="checkbox"
                        checked={all}
                        onChange={(e) => clear(e.target.checked)}
                      />
                      Remove all supported tags
                    </label>
                    <div className="ft-presets">
                      {presets.map((k) => (
                        <button
                          className="secondary"
                          key={k}
                          aria-pressed={!all && removed.includes(k)}
                          onClick={() => {
                            clear(false)
                            remove([k])
                          }}
                        >
                          {label(k)}
                        </button>
                      ))}
                    </div>
                    {!all && (
                      <div className="ft-pair">
                        {editable.map((k) => (
                          <label className="row" key={k}>
                            <input
                              type="checkbox"
                              checked={removed.includes(k)}
                              onChange={(e) =>
                                remove(
                                  e.target.checked
                                    ? [...removed, k]
                                    : removed.filter((v) => v !== k),
                                )
                              }
                            />
                            {label(k)}
                          </label>
                        ))}
                      </div>
                    )}
                  </>
                )
              )}
              <small>
                Copies only. Each output is reopened to verify mapped fields.
                Embedded content and other private data may remain.
              </small>
            </>
          )}
          {view?.note && <div className="ft-note">{view.note}</div>}
          <hr />
          <Destination {...p} />
          <SaveSettings operation={{ tool: "metadata", edit: edit }} />
          {files.length > 1 && (
            <small>
              Applies to all {files.length} selected files. Unsupported
              combinations are reported per file.
            </small>
          )}
          <Button
            className="ft-action"
            disabled={!desktop || p.busy || !view || !changeable}
            onClick={() => p.submit(edit)}
          >
            {mode === "inspect" ? <FileJson /> : <ShieldCheck />}
            {mode === "inspect"
              ? "Export JSON"
              : mode === "clean"
                ? "Save cleaned copies"
                : "Save edited copies"}
          </Button>
        </>
      }
    >
      <Sources {...p} />
      <section className="panel ft-block">
        <div className="row">
          <h3>Properties</h3>
          {files.length > 1 && (
            <>
              <button
                className="link push"
                disabled={index === 0}
                onClick={() => focus(Math.min(index, files.length - 1) - 1)}
              >
                Previous
              </button>
              <small>
                {Math.min(index + 1, files.length)} / {files.length}
              </small>
              <button
                className="link"
                disabled={index >= files.length - 1}
                onClick={() => focus(index + 1)}
              >
                Next
              </button>
            </>
          )}
        </div>
        <div className="ft-pair">
          <input
            type="search"
            aria-label="Find metadata"
            placeholder="Search tags or values…"
            value={query}
            onChange={(e) => search(e.target.value)}
          />
          <select
            aria-label="Metadata category"
            value={group}
            onChange={(e) => filter(e.target.value)}
          >
            <option value="">All categories</option>
            {Object.keys(groups).map((k) => (
              <option key={k}>{k}</option>
            ))}
          </select>
        </div>
        {error ? (
          <p role="alert">{error}</p>
        ) : !view ? (
          <small role="status">
            {file && desktop
              ? "Reading tags…"
              : "Choose a local file to inspect its tags."}
          </small>
        ) : items.length ? (
          <Table
            count={items.length}
            row={(i) => {
              const { k, g, value } = items[i]
              return (
                <>
                  <span title={k}>
                    <small>{g}</small>
                    {k}
                  </span>
                  <span title={value}>{value}</span>
                </>
              )
            }}
          />
        ) : (
          <small>No matching fields.</small>
        )}
        {compare.length > 0 && (
          <>
            <h3>Before and after · current file</h3>
            {compare.map((k) => (
              <div className="ft-change" key={k}>
                <small>{label(k)}</small>
                <span>{view?.fields[k] || "—"}</span>
                <ArrowRight />
                <strong>{mode === "clean" ? "Remove" : set[k]}</strong>
              </div>
            ))}
          </>
        )}
      </section>
    </Layout>
  )
}
