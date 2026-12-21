import {
  ArrowDown,
  ArrowUp,
  Copy,
  GripVertical,
  Plus,
  Trash2,
} from "lucide-react"
import { useState } from "react"
import {
  formats,
  resizeDefaults,
  updateCodec,
  type Format,
} from "../images/recipe"
import { changeFormat, videoFormats, audioFormats } from "../media/plan"
import {
  actions,
  archiveFormats,
  checksums,
  documentFormats,
  make,
  ocrFormats,
  pdfModes,
  titles,
  type Kind,
  type Step,
} from "./plan"

function select(
  label: string,
  values: readonly string[],
  current: string,
  change: (s: string) => void,
) {
  return (
    <label>
      {label}
      <select value={current} onChange={(e) => change(e.target.value)}>
        {values.map((x) => (
          <option key={x} value={x}>
            {x}
          </option>
        ))}
      </select>
    </label>
  )
}
function number(
  label: string,
  n: number,
  change: (x: number) => void,
  min = 0,
  max = 100,
) {
  return (
    <label>
      {label}
      <input
        type="number"
        value={n}
        min={min}
        max={max}
        onChange={(e) => change(Number(e.target.value))}
      />
    </label>
  )
}
function toggle(label: string, value: boolean, change: (x: boolean) => void) {
  return (
    <label className="flowToggle">
      <input
        type="checkbox"
        checked={value}
        onChange={(e) => change(e.target.checked)}
      />
      {label}
    </label>
  )
}
function fields(s: Step, set: (s: Step) => void) {
  switch (s.kind) {
    case "image": {
      const e = s.edit,
        r = e.resize
      const patch = (p: Partial<typeof e>) =>
        set({ ...s, edit: { ...e, ...p } })
      return (
        <>
          {select("Format", formats, e.format, (x) =>
            patch(updateCodec(e, x as Format)),
          )}
          {number("Quality", e.quality, (x) => patch({ quality: x }), 1)}
          {toggle("Resize", !!r, (b) =>
            patch({ resize: b ? resizeDefaults : null }),
          )}
          {r && (
            <>
              {select(
                "Sizing",
                ["fit", "fill", "exact", "percent"],
                r.mode,
                (mode) =>
                  patch({ resize: { ...r, mode: mode as typeof r.mode } }),
              )}
              {r.mode === "percent" ? (
                number(
                  "Scale %",
                  r.percent,
                  (percent) => patch({ resize: { ...r, percent } }),
                  1,
                  1000,
                )
              ) : (
                <>
                  {number(
                    "Width",
                    r.width,
                    (width) => patch({ resize: { ...r, width } }),
                    1,
                    16384,
                  )}
                  {number(
                    "Height",
                    r.height,
                    (height) => patch({ resize: { ...r, height } }),
                    1,
                    16384,
                  )}
                </>
              )}
              {toggle("Avoid upscaling", r.noUpscale, (noUpscale) =>
                patch({ resize: { ...r, noUpscale } }),
              )}
            </>
          )}
          {["webp", "avif"].includes(e.format) &&
            toggle("Lossless", e.lossless, (v) =>
              patch(updateCodec(e, e.format, v)),
            )}
          {toggle("Optimize", e.optimize, (optimize) => patch({ optimize }))}
          {number("Rotate °", e.angle, (angle) => patch({ angle }), -360, 360)}
          {toggle("Flip horizontally", e.flipX, (flipX) => patch({ flipX }))}
        </>
      )
    }
    case "media": {
      const e = s.edit,
        patch = (p: Partial<typeof e>) => set({ ...s, edit: { ...e, ...p } })
      const video = !audioFormats.includes(e.format)
      return (
        <>
          {select(
            "Export as",
            [...videoFormats, ...audioFormats, "gif", "png"],
            e.format,
            (f) =>
              set({
                ...s,
                watermark: videoFormats.includes(f) && s.watermark,
                edit: { ...e, ...changeFormat(f) },
              }),
          )}
          {video && (
            <>
              {number("Quality", e.quality, (quality) => patch({ quality }), 1)}
              {number(
                "Width · 0 auto",
                e.width,
                (width) => patch({ width }),
                0,
                8192,
              )}
              {number(
                "Height · 0 auto",
                e.height,
                (height) => patch({ height }),
                0,
                8192,
              )}
              {number("FPS · 0 auto", e.fps, (fps) => patch({ fps }), 0, 120)}
              {e.format !== "png" &&
                toggle("Text watermark", s.watermark, (watermark) =>
                  set({ ...s, watermark }),
                )}
            </>
          )}
          {e.audio !== "none" &&
            number(
              "Audio kb/s",
              e.audioRate,
              (audioRate) => patch({ audioRate }),
              32,
              320,
            )}
          {number("Start (s)", e.start, (start) => patch({ start }), 0, 604800)}
          {number("End · 0 auto", e.end, (end) => patch({ end }), 0, 604800)}
          {number("Split into", e.parts, (parts) => patch({ parts }), 1, 64)}
          {toggle("Merge inputs", s.merge, (merge) => set({ ...s, merge }))}
          {select(
            "Resources",
            ["balanced", "performance", "power"],
            e.mode,
            (mode) => patch({ mode }),
          )}
        </>
      )
    }
    case "document":
      return (
        <>
          {select("Output", documentFormats, s.edit.format, (format) =>
            set({ ...s, edit: { ...s.edit, format } }),
          )}
          <label>
            Pages
            <input
              value={s.edit.ranges}
              placeholder="All"
              onChange={(e) =>
                set({ ...s, edit: { ...s.edit, ranges: e.target.value } })
              }
            />
          </label>
          {number(
            "DPI",
            s.edit.dpi,
            (dpi) => set({ ...s, edit: { ...s.edit, dpi } }),
            72,
            300,
          )}
        </>
      )
    case "pdf":
      return (
        <>
          {select("Operation", pdfModes, s.mode, (mode) => set({ ...s, mode }))}
          {["compress", "images"].includes(s.mode) &&
            toggle("Lossy images", s.lossy, (lossy) => set({ ...s, lossy }))}
          {s.mode === "compress" &&
            s.lossy &&
            number(
              "Quality",
              s.quality,
              (quality) => set({ ...s, quality }),
              1,
            )}
          {s.mode === "raster" &&
            number("DPI", s.dpi, (dpi) => set({ ...s, dpi }), 36, 600)}
          {s.mode !== "images" && (
            <label>
              Pages
              <input
                placeholder="All"
                value={s.ranges}
                onChange={(e) => set({ ...s, ranges: e.target.value })}
              />
            </label>
          )}
        </>
      )
    case "archive":
      return (
        <>
          {select("Container", archiveFormats, s.format, (format) =>
            set({ ...s, format }),
          )}
          {s.format !== "tar" &&
            number("Level", s.level, (level) => set({ ...s, level }), 1, 9)}
          <small>
            {s.format === "gz"
              ? "One GZIP per input"
              : "Group inputs into one archive"}
          </small>
        </>
      )
    case "metadata":
      return select("Action", actions, s.action, (action) =>
        set({ ...s, action }),
      )
    case "extract":
      return number(
        "Limit MiB",
        s.limit,
        (limit) => set({ ...s, limit }),
        1,
        1048576,
      )
    case "filter":
      return (
        <label>
          Extensions
          <input
            value={s.extensions}
            onChange={(e) => set({ ...s, extensions: e.target.value })}
          />
        </label>
      )
    case "rename":
      return (
        <label>
          Copy name
          <input
            value={s.pattern}
            onChange={(e) => set({ ...s, pattern: e.target.value })}
          />
        </label>
      )
    case "checksum":
      return select("Algorithm", checksums, s.algorithm, (algorithm) =>
        set({ ...s, algorithm }),
      )
    case "ocr":
      return (
        <>
          {select("Output", ocrFormats, s.format, (format) =>
            set({ ...s, format }),
          )}
          <label>
            Pages
            <input
              placeholder="All"
              value={s.pages}
              onChange={(e) => set({ ...s, pages: e.target.value })}
            />
          </label>
          {toggle("English best pack", s.best, (best) => set({ ...s, best }))}
          {["Denoise", "Contrast", "Deskew", "Orient"].map((name, i) => (
            <span key={name}>
              {toggle(name, !!(s.flags & (1 << i)), () =>
                set({ ...s, flags: s.flags ^ (1 << i) }),
              )}
            </span>
          ))}
        </>
      )
    case "cutout":
      return (
        <>
          {select("Transparent", ["png", "webp"], s.format, (format) =>
            set({ ...s, format }),
          )}
          {number(
            "Feather",
            s.feather,
            (feather) => set({ ...s, feather }),
            0,
            25,
          )}
          {number("Smooth", s.smooth, (smooth) => set({ ...s, smooth }))}
          {toggle("Full model pack", s.full, (full) => set({ ...s, full }))}
        </>
      )
    case "info":
      return <small>Write a JSON report for each file.</small>
  }
}
export function Editor({
  steps,
  change,
  preview,
}: {
  steps: Step[]
  change: (next: Step[]) => void
  preview: { detail: string; message: string }[]
}) {
  const [kind, choose] = useState<Kind>("image")
  const move = (from: number, to: number) => {
    if (
      from < 0 ||
      to < 0 ||
      to >= steps.length ||
      from >= steps.length ||
      from === to
    )
      return
    const next = steps.slice()
    next.splice(to, 0, ...next.splice(from, 1))
    change(next)
  }
  return (
    <>
      <div className="row flowAdd">
        <select
          aria-label="Step type"
          value={kind}
          onChange={(e) => choose(e.target.value as Kind)}
        >
          {Object.entries(titles).map(([k, v]) => (
            <option key={k} value={k}>
              {v}
            </option>
          ))}
        </select>
        <button
          className="secondary"
          disabled={steps.length >= 12}
          onClick={() => change([...steps, make(kind)])}
        >
          <Plus /> Add step
        </button>
      </div>
      <ol className="flowLine">
        {steps.map((step, i) => (
          <li
            key={i}
            onDragOver={(e) => e.preventDefault()}
            onDrop={(e) => {
              const d = e.dataTransfer.getData("application/x-step")
              if (d) {
                e.stopPropagation()
                move(+d, i)
              }
            }}
          >
            <div className="row">
              <span className="stepNo">{i + 1}</span>
              <span
                draggable
                title="Drag step"
                onDragStart={(e) =>
                  e.dataTransfer.setData("application/x-step", String(i))
                }
              >
                <GripVertical />
              </span>
              <select
                className="grow"
                aria-label={"Operation " + (i + 1)}
                value={step.kind}
                onChange={(e) =>
                  change(
                    steps.map((s, j) =>
                      j === i ? make(e.target.value as Kind) : s,
                    ),
                  )
                }
              >
                {Object.entries(titles).map(([k, v]) => (
                  <option value={k} key={k}>
                    {v}
                  </option>
                ))}
              </select>
              <button
                title="Move up"
                disabled={!i}
                onClick={() => move(i, i - 1)}
              >
                <ArrowUp />
              </button>
              <button
                title="Move down"
                disabled={i === steps.length - 1}
                onClick={() => move(i, i + 1)}
              >
                <ArrowDown />
              </button>
              <button
                title="Duplicate step"
                disabled={steps.length >= 12}
                onClick={() =>
                  change([
                    ...steps.slice(0, i + 1),
                    step,
                    ...steps.slice(i + 1),
                  ])
                }
              >
                <Copy />
              </button>
              <button
                title="Remove step"
                onClick={() => change(steps.filter((_, j) => j !== i))}
              >
                <Trash2 />
              </button>
            </div>
            <div className="flowFields">
              {fields(step, (value) =>
                change(steps.map((s, j) => (i === j ? value : s))),
              )}
            </div>
            <small className={preview[i].message ? "Failed" : ""}>
              {preview[i].message || "→ " + preview[i].detail}
            </small>
          </li>
        ))}
      </ol>
    </>
  )
}
