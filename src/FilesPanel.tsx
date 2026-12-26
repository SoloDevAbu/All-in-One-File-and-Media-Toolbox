import { memo, useRef } from "react"
import { useVirtualizer } from "@tanstack/react-virtual"
import { FolderOpen, X } from "lucide-react"
import { displayPath, type Info, size } from "./model"
import { Thumbnail } from "./Workspace"

// Avoid initializing ICU on the empty dashboard. Share one formatter across rows.
let date: Intl.DateTimeFormat | undefined
function modified(seconds: number) {
  date ??= new Intl.DateTimeFormat()
  return date.format(seconds * 1000)
}

const FileRow = memo(function FileRow({
  f,
  offset,
  toggle,
  remove,
}: {
  f: Info & { selected: boolean }
  offset: number
  toggle: (path?: string) => void
  remove: (path?: string) => void
}) {
  return (
    <div
      className="row file"
      style={{
        position: "absolute",
        width: "100%",
        height: 68,
        top: 0,
        transform: "translateY(" + offset + "px)",
      }}
    >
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
          {f.modified != null && " · " + modified(f.modified)}
        </small>
      </div>
      <button title={"Remove " + f.name} onClick={() => remove(f.path)}>
        <X />
      </button>
    </div>
  )
})

export default function FilesPanel({
  files,
  selectedCount,
  toggle,
  remove,
  pick,
}: {
  selectedCount: number
  files: (Info & { selected: boolean })[]
  toggle: (path?: string) => void
  remove: (path?: string) => void
  pick: (folder: boolean) => void
}) {
  const scroll = useRef<HTMLDivElement>(null)
  const rows = useVirtualizer({
    count: files.length,
    getScrollElement: () => scroll.current,
    estimateSize: () => 68,
    overscan: 4,
  })
  return (
    <section className="panel">
      <div className="row fileHead">
        <input
          aria-label="Select all"
          ref={(input) => {
            if (input)
              input.indeterminate =
                selectedCount > 0 && selectedCount < files.length
          }}
          type="checkbox"
          checked={files.length === selectedCount}
          onChange={() => toggle()}
        />
        <strong>
          {selectedCount} of {files.length} selected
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
      <div className="fileList" ref={scroll}>
        <div style={{ height: rows.getTotalSize(), position: "relative" }}>
          {rows.getVirtualItems().map((row) => {
            const f = files[row.index]
            return (
              <FileRow
                key={f.path}
                f={f}
                offset={row.start}
                toggle={toggle}
                remove={remove}
              />
            )
          })}
        </div>
      </div>
    </section>
  )
}
