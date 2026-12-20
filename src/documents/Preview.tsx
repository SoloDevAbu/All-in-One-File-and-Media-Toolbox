import { useRef, useState } from "react"
import { useVirtualizer } from "@tanstack/react-virtual"
import { Copy, ChevronRight, ChevronLeft } from "lucide-react"
import type { Preview } from "./plan"
export default function PreviewPane({
  data,
  offset,
  go,
  query,
}: {
  data: Preview
  offset: number
  go: (n: number) => void
  query: string
}) {
  const scroll = useRef<HTMLDivElement>(null)
  const [copy, status] = useState("Copy view")
  const isSheet = data.sheets.length > 0
  const rows = useVirtualizer({
    count: data.rows.length,
    getScrollElement: () => scroll.current,
    estimateSize: () => (isSheet ? 36 : 44),
    overscan: 5,
  })
  const width = Math.max(1, ...data.rows.map((row) => row.length))
  const write = async () => {
    try {
      await navigator.clipboard.writeText(
        data.rows.map((r) => r.join("\t")).join("\n"),
      )
      status("Copied")
    } catch {
      status("Select text to copy")
    }
  }
  return (
    <>
      <div
        className={"docScroll " + (isSheet ? "docSheet" : "docPaper")}
        ref={scroll}
      >
        {data.scanned ? (
          <p>No searchable text here. Scanned pages require OCR.</p>
        ) : !data.rows.length ? (
          <p>
            {query
              ? "No matching rows or paragraphs."
              : "No readable text in this selection."}
          </p>
        ) : (
          <div
            style={{
              position: "relative",
              height: rows.getTotalSize(),
              minWidth: isSheet ? width * 145 + 46 : undefined,
            }}
          >
            {rows.getVirtualItems().map((row) => (
              <div
                className="docRow"
                data-index={row.index}
                key={row.key}
                ref={rows.measureElement}
                style={{ transform: "translateY(" + row.start + "px)" }}
              >
                <span>{offset + row.index + 1}</span>
                {Array.from({ length: width }, (_, i) => (
                  <div key={i}>{data.rows[row.index][i]}</div>
                ))}
              </div>
            ))}
          </div>
        )}
      </div>
      <div className="docBar docBottom">
        <button disabled={!data.rows.length} onClick={write}>
          <Copy />
          {copy}
        </button>
        <span className="push">
          {data.rows.length
            ? offset + 1 + "–" + (offset + data.rows.length)
            : "0"}{" "}
          {query ? "matches" : isSheet ? "rows" : "lines"}
        </span>
        <button
          title="Previous results"
          disabled={!offset}
          onClick={() => go(offset - 80)}
        >
          <ChevronLeft />
        </button>
        <button
          title="Next results"
          disabled={!data.more}
          onClick={() => go(offset + 80)}
        >
          <ChevronRight />
        </button>
      </div>
      {data.truncated && (
        <small>
          Long lines and columns beyond 24 are shortened in this preview and
          copy.
        </small>
      )}
    </>
  )
}
