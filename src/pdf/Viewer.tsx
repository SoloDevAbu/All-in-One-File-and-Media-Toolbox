import { useEffect, useRef, useState } from "react"
import { useVirtualizer } from "@tanstack/react-virtual"
import { invoke, convertFileSrc } from "@tauri-apps/api/core"
import {
  ChevronLeft,
  ChevronRight,
  Maximize,
  Minus,
  Plus,
  Search,
  GripVertical,
} from "lucide-react"
import type { Details, Page, Source } from "./plan"
export function view<T>(path: string, password: string, request: object) {
  return invoke<T>("pdf_view", { path, password, request })
}
type Props = {
  files: Source[]
  details: Details[]
  password: string
  pages: Page[]
  index: number
  selected: Set<number>
  select: (n: number, add?: boolean, range?: boolean) => void
  reorder?: (from: number, to: number) => void
}

let nextRender = 0
export function Sheet({
  path,
  password,
  page,
  small,
}: {
  path: string
  password: string
  page: Page
  small?: boolean
}) {
  const [url, setUrl] = useState("")
  const [error, setError] = useState(false)
  useEffect(() => {
    let live = true
    setUrl("")
    setError(false)
    if (!page.page) return
    let pending = 0
    const draw = async () => {
      for (const edge of small ? [130] : [420, 1600]) {
        if (!live) return
        try {
          const key = await view<string>(path, password, {
            kind: "render",
            id: (pending = ++nextRender),
            page: page.page,
            edge,
          })
          pending = 0
          if (live) setUrl(convertFileSrc(key, "pdfview"))
        } catch {
          if (live && edge !== 1600) setError(true)
          break
        }
      }
    }
    const timer = setTimeout(() => void draw(), small ? 85 : 30)
    return () => {
      live = false
      if (pending) void invoke("pdf_abort", { id: pending })
      clearTimeout(timer)
    }
  }, [path, password, page.page, small])
  const style = { transform: "rotate(" + page.turn + "deg)" }
  if (!page.page) return <div style={style} className="pdfBlank" />
  return error ? (
    <small>Preview unavailable</small>
  ) : url ? (
    <img
      draggable={false}
      alt={"Source page " + page.page}
      style={style}
      src={url}
      onError={() => setError(true)}
    />
  ) : (
    <span className="pdfLoading">…</span>
  )
}
function Thumbs({
  files,
  pages,
  password,
  index,
  selected,
  select,
  reorder,
}: Props) {
  const ref = useRef<HTMLDivElement>(null)
  const rows = useVirtualizer({
    count: pages.length,
    getScrollElement: () => ref.current,
    estimateSize: () => 128,
    overscan: 2,
  })
  const [target, setTarget] = useState(-1)
  const from = useRef(-1)
  useEffect(() => {
    rows.scrollToIndex(index, { align: "auto" })
  }, [index, rows])
  function locate(y: number) {
    const el = ref.current!
    const box = el.getBoundingClientRect()
    if (y < box.top + 20) el.scrollTop -= 42
    if (y > box.bottom - 20) el.scrollTop += 42
    return Math.max(
      0,
      Math.min(
        pages.length - 1,
        Math.floor((y - box.top + el.scrollTop) / 128),
      ),
    )
  }
  return (
    <div
      className="pdfThumbs"
      ref={ref}
      aria-label="Page thumbnails"
      onPointerMove={(e) => {
        if (from.current >= 0) setTarget(locate(e.clientY))
      }}
      onPointerUp={(e) => {
        if (from.current >= 0) reorder?.(from.current, locate(e.clientY))
        from.current = -1
        setTarget(-1)
      }}
      onLostPointerCapture={() => {
        from.current = -1
        setTarget(-1)
      }}
    >
      <div style={{ height: rows.getTotalSize(), position: "relative" }}>
        {rows.getVirtualItems().map(({ index: i, start }) => {
          const page = pages[i]
          return (
            <div
              key={i}
              className={"pdfTile" + (target === i ? " dropping" : "")}
              style={{ top: start }}
            >
              {reorder && (
                <span
                  title="Drag to reorder"
                  className="pdfGrip"
                  onPointerDown={(e) => {
                    ref.current?.setPointerCapture(e.pointerId)
                    from.current = i
                    setTarget(i)
                  }}
                >
                  <GripVertical />
                </span>
              )}
              <button
                aria-label={"Page " + (i + 1)}
                aria-current={index === i ? "page" : undefined}
                aria-pressed={selected.has(i)}
                onClick={(e) => select(i, e.metaKey || e.ctrlKey, e.shiftKey)}
                title={
                  page.page
                    ? files[page.file].name + " · " + page.page
                    : "Blank"
                }
              >
                <Sheet
                  page={page}
                  path={files[page.file].path}
                  password={password}
                  small
                />
                <b>{i + 1}</b>
              </button>
            </div>
          )
        })}
      </div>
    </div>
  )
}
function Find({ files, details, pages, select, password }: Props) {
  const [query, set] = useState("")
  const [results, resultsSet] = useState<number[]>([])
  const [status, show] = useState("")
  useEffect(() => {
    let live = true
    resultsSet([])
    show("")
    if (!query.trim()) return
    const search = async () => {
      show("Searching…")
      const hits = details.map(() => new Set<number>())
      for (let i = 0; i < details.length; i++) {
        for (let from = 1; from <= details[i].pages; from += 32) {
          const found = await view<number[]>(files[i].path, password, {
            kind: "search",
            query,
            from,
          })
          if (!live) return
          for (const page of found) hits[i].add(page)
        }
      }
      const match = pages.flatMap((p, i) =>
        hits[p.file].has(p.page) ? [i] : [],
      )
      resultsSet(match)
      show(match.length ? match.length + " pages" : "No matches")
    }
    const timer = setTimeout(
      () =>
        void search().catch(() => {
          if (live) show("Search failed")
        }),
      320,
    )
    return () => {
      live = false
      clearTimeout(timer)
    }
  }, [query, files, details, password, pages])
  const [at, jump] = useState(0)
  return (
    <form
      className="pdfFind"
      onSubmit={(e) => {
        e.preventDefault()
        if (results.length) {
          select(results[at % results.length])
          jump(at + 1)
        }
      }}
    >
      <Search />
      <input
        type="search"
        maxLength={100}
        placeholder="Find text"
        aria-label="Find text"
        value={query}
        onChange={(e) => {
          set(e.target.value)
          jump(0)
        }}
      />
      <small>{status}</small>
      {results.length > 0 && (
        <button title="Next matching page">
          <ChevronRight />
        </button>
      )}
    </form>
  )
}
export function Viewer(props: Props) {
  const { index, select, files, password, pages } = props
  const page = pages[index]
  const [zoom, set] = useState(1)
  const ref = useRef<HTMLDivElement>(null)
  const drag = useRef<number[] | null>(null)
  const [number, edit] = useState("")
  useEffect(() => {
    ref.current?.scrollTo(0, 0)
    edit("")
  }, [index])
  return (
    <div className="studioCard pdfView">
      <div className="pdfBar">
        <button
          title="Previous page"
          disabled={!index}
          onClick={() => select(index - 1)}
        >
          <ChevronLeft />
        </button>
        <input
          aria-label="Go to page"
          inputMode="numeric"
          value={number || index + 1}
          onFocus={(e) => e.target.select()}
          onChange={(e) => edit(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter") e.currentTarget.blur()
          }}
          onBlur={() => {
            if (
              Number.isInteger(Number(number)) &&
              Number(number) >= 1 &&
              Number(number) <= pages.length
            )
              select(Number(number) - 1)
            edit("")
          }}
        />
        <span>/ {pages.length}</span>
        <button
          title="Next page"
          disabled={index >= pages.length - 1}
          onClick={() => select(index + 1)}
        >
          <ChevronRight />
        </button>
        <Find {...props} />
        <button
          title="Zoom out"
          disabled={zoom <= 0.5}
          onClick={() => set(zoom - 0.25)}
        >
          <Minus />
        </button>
        <span>{Math.round(zoom * 100)}%</span>
        <button
          title="Zoom in"
          disabled={zoom >= 4}
          onClick={() => set(zoom + 0.25)}
        >
          <Plus />
        </button>
        <button title="Fit to page" onClick={() => set(1)}>
          <Maximize />
        </button>
      </div>
      <div className="pdfSpread">
        <Thumbs {...props} />
        <div
          className="pdfPaper"
          ref={ref}
          onPointerDown={(e) => {
            e.currentTarget.setPointerCapture(e.pointerId)
            drag.current = [
              e.clientX + e.currentTarget.scrollLeft,
              e.clientY + e.currentTarget.scrollTop,
            ]
          }}
          onPointerMove={(e) => {
            if (drag.current)
              e.currentTarget.scrollTo(
                drag.current[0] - e.clientX,
                drag.current[1] - e.clientY,
              )
          }}
          onLostPointerCapture={() => {
            drag.current = null
          }}
        >
          <div style={{ width: zoom * 100 + "%", height: zoom * 100 + "%" }}>
            <Sheet
              path={files[page.file].path}
              page={page}
              password={password}
            />
          </div>
        </div>
      </div>
    </div>
  )
}
