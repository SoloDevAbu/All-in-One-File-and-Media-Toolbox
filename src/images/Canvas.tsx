import { useRef, useState, useLayoutEffect, type PointerEvent } from "react"
import { Minus, Plus, Maximize, Columns2, Crop, Eye } from "lucide-react"
import { clamp, dragCrop, type Preview, type Box } from "./recipe"

type Mode = "result" | "compare" | "crop"
export function Canvas({
  view,
  crop,
  commit,
  ratio,
  mode,
  setMode,
  busy,
}: {
  view: Preview
  crop: Box | null
  commit: (crop: Box) => void
  ratio: number
  mode: Mode
  setMode: (m: Mode) => void
  busy: boolean
}) {
  const [zoom, setZoom] = useState(1)
  const [pan, setPan] = useState({ x: 0, y: 0 })
  const [split, setSplit] = useState(50)
  const [draft, setDraft] = useState<Box | null>(null)
  const pending = useRef<Box | null>(null)
  const drag = useRef<{
    x: number
    y: number
    handle: string
    box: Box | null
    origin: typeof pan
  } | null>(null)
  const frame = useRef<HTMLDivElement>(null)
  const stage = useRef<HTMLDivElement>(null)
  const [bounds, setBounds] = useState([1, 1])
  useLayoutEffect(() => {
    const target = stage.current!
    const observer = new ResizeObserver(
      ([entry]) =>
        entry.contentRect.width > 0 &&
        setBounds([entry.contentRect.width, entry.contentRect.height]),
    )
    observer.observe(target)
    return () => observer.disconnect()
  }, [])
  const [w, h] = view.original
  const [dw, dh] = mode === "crop" ? view.original : view.result
  const scale = Math.min((bounds[0] - 38) / dw, (bounds[1] - 38) / dh) * zoom
  const fit = () => {
    setZoom(1)
    setPan({ x: 0, y: 0 })
  }
  const box = draft || crop
  function begin(e: PointerEvent<HTMLDivElement>) {
    if ((e.target as HTMLElement).closest("input")) return
    e.currentTarget.setPointerCapture(e.pointerId)
    drag.current = {
      x: e.clientX,
      y: e.clientY,
      handle: (e.target as HTMLElement).dataset.handle ?? "",
      box: crop,
      origin: pan,
    }
  }
  function move(e: PointerEvent<HTMLDivElement>) {
    const start = drag.current
    if (!start) return
    const dx = e.clientX - start.x,
      dy = e.clientY - start.y
    if (start.handle && start.box) {
      const rect = frame.current!.getBoundingClientRect()
      const next = dragCrop(
        start.box,
        start.handle,
        Math.round((dx * w) / rect.width),
        Math.round((dy * h) / rect.height),
        view.original,
        ratio,
      )
      pending.current = next
      setDraft(next)
    } else {
      setPan({
        x: clamp(start.origin.x + dx, -dw * scale * 0.8, dw * scale * 0.8),
        y: clamp(start.origin.y + dy, -dh * scale * 0.8, dh * scale * 0.8),
      })
    }
  }
  function finish(cancel = false) {
    // The final move and pointer-up can share a React render frame.
    if (pending.current && !cancel) commit(pending.current)
    pending.current = null
    drag.current = null
    setDraft(null)
  }
  return (
    <section className="studioPreview">
      <div className="row imageTools">
        <div className="segments">
          <button
            aria-pressed={mode === "result"}
            onClick={() => {
              fit()
              setMode("result")
            }}
          >
            <Eye />
            Result
          </button>
          <button
            aria-pressed={mode === "compare"}
            onClick={() => {
              fit()
              setMode("compare")
            }}
          >
            <Columns2 />
            Compare
          </button>
          {crop && (
            <button
              aria-pressed={mode === "crop"}
              onClick={() => {
                fit()
                setMode("crop")
              }}
            >
              <Crop />
              Crop
            </button>
          )}
        </div>
        <button
          className="push"
          title="Zoom out"
          disabled={zoom <= 0.5}
          onClick={() => setZoom(Math.max(0.5, zoom - 0.25))}
        >
          <Minus />
        </button>
        <small>{Math.round(zoom * 100)}%</small>
        <button
          title="Zoom in"
          disabled={zoom >= 5}
          onClick={() => setZoom(Math.min(5, zoom + 0.25))}
        >
          <Plus />
        </button>
        <button title="Fit to preview" onClick={fit}>
          <Maximize />
        </button>
      </div>
      <div
        className="stage"
        ref={stage}
        onDoubleClick={fit}
        onPointerDown={begin}
        onPointerMove={move}
        onPointerUp={() => finish()}
        onPointerCancel={() => finish(true)}
      >
        <div
          className="art"
          ref={frame}
          style={{
            width: Math.max(1, dw * scale),
            height: Math.max(1, dh * scale),
            transform: "translate(" + pan.x + "px," + pan.y + "px)",
          }}
        >
          <img
            draggable={false}
            src={mode === "crop" ? view.before : view.after}
            alt={mode === "crop" ? "Crop source" : "Edited preview"}
          />
          {mode === "compare" && (
            <>
              <img
                draggable={false}
                className="original"
                src={view.before}
                alt="Original"
                style={{ clipPath: "inset(0 " + (100 - split) + "% 0 0)" }}
              />
              <div className="divider" style={{ left: split + "%" }}>
                <span>‹ ›</span>
              </div>
              <input
                className="reveal"
                type="range"
                aria-label="Before and after"
                min="0"
                max="100"
                value={split}
                onChange={(e) => setSplit(+e.target.value)}
              />
            </>
          )}
          {mode === "crop" && box && (
            <div
              className="cropBox"
              data-handle="move"
              style={{
                left: (100 * box.x) / w + "%",
                top: (100 * box.y) / h + "%",
                width: (100 * box.width) / w + "%",
                height: (100 * box.height) / h + "%",
              }}
            >
              {["nw", "n", "ne", "e", "se", "s", "sw", "w"].map((d) => (
                <span
                  key={d}
                  data-handle={d}
                  style={{
                    cursor: d + "-resize",
                    left: d.includes("e")
                      ? "100%"
                      : d.includes("w")
                        ? 0
                        : "50%",
                    top: d.includes("s") ? "100%" : d.includes("n") ? 0 : "50%",
                  }}
                />
              ))}
            </div>
          )}
        </div>
        {mode === "compare" && (
          <>
            <span className="beforeLabel">Before</span>
            <span className="afterLabel">After</span>
          </>
        )}
        {busy && <small role="status">Updating…</small>}
      </div>
    </section>
  )
}
