import { useEffect, useRef, type ReactNode } from "react"
import { useVirtualizer } from "@tanstack/react-virtual"
import { desktop, type Info } from "../model"
import FilesPanel from "../FilesPanel"
import { workspaceKey, DropZone, type DestinationProps } from "../Workspace"
import "./studio.css"
export type Inputs = {
  files: (Info & { selected: boolean })[]
  pick: (folder: boolean, recursive?: boolean) => void
  toggle: (path?: string) => void
  remove: (path?: string) => void
  busy: boolean
}
export type StudioProps = Inputs & DestinationProps
export function Sources(p: Inputs) {
  const pick = (folder: boolean) => p.pick(folder, true)
  useEffect(() => {
    function keys(e: KeyboardEvent) {
      if (!workspaceKey(e)) return
      if (!e.ctrlKey && !e.metaKey) return
      if (e.key.toLowerCase() === "o") {
        e.preventDefault()
        pick(e.shiftKey)
      }
      if (e.key.toLowerCase() === "f") {
        const field = document.querySelector<HTMLInputElement>(
          ".ft input[type=search]",
        )
        if (field) {
          e.preventDefault()
          field.focus()
        }
      }
    }
    window.addEventListener("keydown", keys)
    return () => window.removeEventListener("keydown", keys)
  })
  return p.files.length ? (
    <FilesPanel
      {...p}
      selectedCount={p.files.filter((f) => f.selected).length}
      pick={pick}
    />
  ) : (
    <DropZone compact pick={pick} />
  )
}
export function Table({
  count,
  row,
}: {
  count: number
  row: (i: number) => ReactNode
}) {
  const scroll = useRef<HTMLDivElement>(null)
  const rows = useVirtualizer({
    count,
    getScrollElement: () => scroll.current,
    estimateSize: () => 48,
    overscan: 5,
  })
  return (
    <div ref={scroll} className="ft-scroll" role="list">
      <div style={{ height: rows.getTotalSize(), position: "relative" }}>
        {rows.getVirtualItems().map((r) => (
          <div
            key={r.index}
            role="listitem"
            className="ft-row"
            style={{ transform: "translateY(" + r.start + "px)" }}
          >
            {row(r.index)}
          </div>
        ))}
      </div>
    </div>
  )
}
export function Layout({
  children,
  tools,
  summary,
}: {
  children: ReactNode
  tools: ReactNode
  summary: ReactNode
}) {
  return (
    <div className="ft">
      <div className="ft-main">
        {summary}
        {children}
      </div>
      <section className="panel ft-options">
        {tools}
        {!desktop && (
          <small>
            Desktop required for local processing and native previews.
          </small>
        )}
      </section>
    </div>
  )
}
export function Summary({
  icon,
  title,
  children,
}: {
  icon: ReactNode
  title: string
  children: ReactNode
}) {
  return (
    <div className="ft-summary">
      <span>{icon}</span>
      <div>
        <strong>{title}</strong>
        <small>{children}</small>
      </div>
    </div>
  )
}
export function Tabs<T extends string>({
  value,
  items,
  onChange,
}: {
  value: T
  items: Record<T, string>
  onChange: (v: T) => void
}) {
  return (
    <div className="segments">
      {(Object.keys(items) as T[]).map((id) => (
        <button
          key={id}
          aria-pressed={value === id}
          onClick={() => onChange(id)}
        >
          {items[id]}
        </button>
      ))}
    </div>
  )
}
