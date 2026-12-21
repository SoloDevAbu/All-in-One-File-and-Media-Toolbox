import { useState, useRef, useEffect, type PointerEvent } from "react"
import { invoke, convertFileSrc } from "@tauri-apps/api/core"
import { Minus, Plus, Move, RotateCcw, Undo2, Redo2 } from "lucide-react"
import { Sheet, view } from "../pdf/Viewer"
import { desktop, type Info } from "../model"
import { box, type History, type Stroke, type Point, type Region } from "./plan"

type Props = {
  file: Info
  ocr: boolean
  mask: string
  region?: Region
  select: (r?: Region) => void
  history: History
  draw: (s: Stroke | "undo" | "redo" | "reset") => void
}
export default function Canvas({
  file,
  ocr,
  mask,
  region,
  select,
  history,
  draw,
}: Props) {
  const pdf = ocr && /\.pdf$/i.test(file.name)
  const [page, turn] = useState(1),
    [count, total] = useState(1),
    [url, show] = useState(""),
    [error, fail] = useState("")
  const [mode, tool] = useState(ocr ? "select" : "pan"),
    [radius, size] = useState(4),
    [compare, slide] = useState(35)
  const [zoom, scale] = useState(1),
    [pan, move] = useState<Point>([0, 0])
  const start = useRef<Point | null>(null),
    points = useRef<Point[]>([]),
    ink = useRef<SVGPolylineElement>(null)
  const [selection, setBox] = useState<Region>()
  const rect = selection ?? region
  useEffect(() => {
    let live = true
    if (!desktop) return
    const result = pdf
      ? view<{ pages: number }>(file.path, "", { kind: "info" }).then((v) => {
          if (live) total(v.pages)
        })
      : invoke<string>("vision", {
          request: { kind: "source", path: file.path },
        }).then((key) => {
          if (live) show(convertFileSrc(key, "pdfview"))
        })
    result.catch((e) => {
      if (live) fail(String(e))
    })
    return () => {
      live = false
    }
  }, [file.path, pdf])
  const limit = (n: number) => Math.min(1, Math.max(0, n))
  function drag(
    e: PointerEvent<HTMLDivElement>,
    phase: "start" | "move" | "end",
  ) {
    const el = e.currentTarget
    if (phase === "start") {
      el.setPointerCapture(e.pointerId)
      start.current = [e.clientX - pan[0], e.clientY - pan[1]]
      points.current = []
    }
    if (!start.current) return
    const r = el.getBoundingClientRect()
    const pt: Point = [
      limit((e.clientX - r.left) / r.width),
      limit((e.clientY - r.top) / r.height),
    ]
    if (mode === "pan") {
      const clamp = (v: number, max: number) => Math.max(-max, Math.min(max, v))
      move([
        clamp(e.clientX - start.current[0], r.width * 0.75),
        clamp(e.clientY - start.current[1], r.height * 0.75),
      ])
    } else if (mode === "select") {
      if (!points.current.length) points.current.push(pt)
      const b = box(points.current[0], pt)
      if (phase === "end") {
        select(b[2] > 0.01 && b[3] > 0.01 ? b : undefined)
        setBox(undefined)
      } else setBox(b)
    } else if (mask) {
      const last = points.current.at(-1)
      if (!last || Math.hypot(pt[0] - last[0], pt[1] - last[1]) > 0.002)
        points.current.push(pt)
      if (phase === "end") {
        draw({
          restore: mode === "restore",
          radius: radius / 100,
          points: points.current,
        })
        ink.current?.removeAttribute("points")
      } else if (ink.current) {
        ink.current.setAttribute(
          "stroke-width",
          String((((2 * radius) / 100) * Math.min(r.width, r.height)) / zoom),
        )
        ink.current.setAttribute(
          "points",
          points.current
            .map(([x, y]) =>
              [(x * r.width) / zoom, (y * r.height) / zoom].join(","),
            )
            .join(" "),
        )
      }
    }
    if (phase === "end") start.current = null
  }
  const fit = () => {
    scale(1)
    move([0, 0])
  }
  const pages = Array.from(
    { length: Math.min(count, 5) },
    (_, i) => Math.max(1, Math.min(page - 2, count - 4)) + i,
  )
  return (
    <section className="panel ft-block vision-canvas">
      <div className="row vbar">
        <strong className="grow">
          {pdf ? "Page " + page + " of " + count : file.name}
        </strong>
        <button
          aria-label="Pan"
          aria-pressed={mode === "pan"}
          onClick={() => tool("pan")}
        >
          <Move />
        </button>
        <button
          aria-label="Zoom out"
          disabled={zoom <= 1}
          onClick={() => {
            scale(zoom - 0.5)
            move([0, 0])
          }}
        >
          <Minus />
        </button>
        <button title="Fit preview" onClick={fit}>
          {zoom * 100}%
        </button>
        <button
          aria-label="Zoom in"
          disabled={zoom >= 5}
          onClick={() => scale(zoom + 0.5)}
        >
          <Plus />
        </button>
      </div>
      <div className="vstage">
        {error ? (
          <p role="alert">{error}</p>
        ) : (
          <div
            className={"vframe " + mode}
            style={{
              transform:
                "translate(" +
                pan[0] +
                "px," +
                pan[1] +
                "px) scale(" +
                zoom +
                ")",
            }}
            onPointerDown={(e) => drag(e, "start")}
            onPointerMove={(e) => drag(e, "move")}
            onPointerUp={(e) => drag(e, "end")}
            onPointerCancel={() => {
              start.current = null
              setBox(undefined)
              ink.current?.removeAttribute("points")
            }}
          >
            {pdf ? (
              <Sheet
                path={file.path}
                password=""
                page={{ page, turn: 0, file: 0 }}
              />
            ) : url ? (
              <img
                alt="Original"
                draggable={false}
                src={url}
                onError={() => fail("Preview unavailable")}
              />
            ) : (
              <small>Preparing preview…</small>
            )}
            {mask && (
              <>
                <div
                  className="vresult"
                  style={{ clipPath: "inset(0 0 0 " + compare + "%)" }}
                >
                  <img draggable={false} alt="Foreground preview" src={mask} />
                </div>
                <span className="vdivider" style={{ left: compare + "%" }} />
              </>
            )}
            {rect && (
              <div
                className="vrect"
                style={{
                  left: rect[0] * 100 + "%",
                  top: rect[1] * 100 + "%",
                  width: rect[2] * 100 + "%",
                  height: rect[3] * 100 + "%",
                }}
              />
            )}
            <svg className="vink">
              <polyline
                ref={ink}
                fill="none"
                stroke={mode === "erase" ? "#fc596c" : "#24bf8a"}
                strokeLinecap="round"
                strokeLinejoin="round"
              />
            </svg>
          </div>
        )}
      </div>
      {pdf && (
        <div className="vpages">
          {pages.map((n) => (
            <button
              key={n}
              aria-pressed={page === n}
              onClick={() => {
                turn(n)
                fit()
              }}
            >
              <Sheet
                path={file.path}
                password=""
                page={{ page: n, file: 0, turn: 0 }}
                small
              />
              {n}
            </button>
          ))}
          <label>
            Go to page
            <input
              type="number"
              min={1}
              max={count}
              value={page}
              onChange={(e) =>
                turn(
                  Math.max(
                    1,
                    Math.min(count, Math.round(Number(e.target.value))),
                  ),
                )
              }
            />
          </label>
        </div>
      )}
      {ocr ? (
        <div className="row vbar">
          <button
            aria-pressed={mode === "select"}
            onClick={() => tool("select")}
          >
            Select region
          </button>
          <small>
            {region
              ? "Same region on selected pages"
              : "Drag over text to read a region"}
          </small>
          {region && (
            <button className="push" onClick={() => select()}>
              Full page
            </button>
          )}
        </div>
      ) : (
        mask && (
          <>
            <div className="row">
              <small>Before</small>
              <input
                type="range"
                aria-label="Before and after"
                min={0}
                max={100}
                value={compare}
                onChange={(e) => slide(+e.target.value)}
              />
              <small>After</small>
            </div>
            <div className="row vbar">
              {["erase", "restore"].map((m) => (
                <button
                  key={m}
                  aria-pressed={mode === m}
                  onClick={() => {
                    tool(m)
                    slide(0)
                  }}
                >
                  {m === "erase" ? "Erase" : "Restore"}
                </button>
              ))}
              <button
                className="push"
                aria-label="Undo stroke"
                disabled={!history.done.length}
                onClick={() => draw("undo")}
              >
                <Undo2 />
              </button>
              <button
                aria-label="Redo stroke"
                disabled={!history.next.length}
                onClick={() => draw("redo")}
              >
                <Redo2 />
              </button>
              <button aria-label="Reset strokes" onClick={() => draw("reset")}>
                <RotateCcw />
              </button>
            </div>
            {mode !== "pan" && (
              <label>
                Brush radius · {radius}%
                <input
                  type="range"
                  min={1}
                  max={16}
                  value={radius}
                  onChange={(e) => size(+e.target.value)}
                />
              </label>
            )}
          </>
        )
      )}
    </section>
  )
}
