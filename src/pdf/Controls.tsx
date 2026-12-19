import { useState } from "react"
import {
  ArrowUp,
  ArrowDown,
  RotateCw,
  Copy,
  ArrowDownUp,
  Trash2,
  FilePlus2,
} from "lucide-react"
import { size } from "../model"
import {
  presets,
  selectedRange,
  type Settings,
  type Source,
  type Page,
  type Edit,
} from "./plan"
import { view } from "./Viewer"

type Props = {
  edit: Settings
  update: (v: Partial<Settings>) => void
  selected: Set<number>
  photos: Source[]
}
export function Controls({ edit: e, update: set, selected, photos }: Props) {
  const m = e.mode
  const [custom, setCustom] = useState(false)
  const preset = Object.keys(presets).find((key) =>
    Object.entries(presets[key]).every(
      ([k, v]) => e[k as keyof Settings] === v,
    ),
  )
  function check(key: keyof Settings, name: string) {
    return (
      <label className="check">
        <input
          type="checkbox"
          checked={!!e[key]}
          onChange={(ev) => set({ [key]: ev.target.checked })}
        />
        {name}
      </label>
    )
  }
  function number(key: keyof Settings, name: string, min: number, max: number) {
    return (
      <label>
        {name}
        <input
          type="number"
          min={min}
          max={max}
          value={Number(e[key])}
          onChange={(ev) => set({ [key]: +ev.target.value })}
        />
      </label>
    )
  }
  function field(key: keyof Settings, name: string, placeholder = "") {
    return (
      <label key={key}>
        {name}
        <input
          type="text"
          placeholder={placeholder}
          maxLength={key === "ranges" ? 60000 : 128}
          value={String(e[key])}
          onChange={(ev) => set({ [key]: ev.target.value })}
        />
      </label>
    )
  }
  return (
    <>
      {m === "split" && check("individual", "One file per page")}
      {[
        "split",
        "extract",
        "text",
        "stamp",
        "crop",
        "raster",
        "embedded",
      ].includes(m) && (
        <>
          {field("ranges", "Page ranges", "All pages · e.g. 1-3, 5")}
          {selected.size > 0 && (
            <button
              className="link"
              onClick={() => set({ ranges: selectedRange(selected) })}
            >
              Use selected pages ({selected.size})
            </button>
          )}
          {m === "split" && !e.individual && (
            <small>Each comma-separated range becomes a PDF.</small>
          )}
        </>
      )}
      {m === "compress" && (
        <>
          <label>
            Compression preset
            <select
              value={custom ? "Custom" : (preset ?? "Custom")}
              onChange={(ev) => {
                setCustom(ev.target.value === "Custom")
                if (presets[ev.target.value]) set(presets[ev.target.value])
              }}
            >
              {[...Object.keys(presets), "Custom"].map((v) => (
                <option key={v}>{v}</option>
              ))}
            </select>
          </label>
          {check("strip", "Remove metadata")}
          <small>
            Optimize structure and identical images while retaining text and
            vector paths.
          </small>
        </>
      )}
      {["compress", "images"].includes(m) && (
        <>
          {check("lossy", "Allow lossy JPEG compression")}
          {e.lossy && m === "compress" && (
            <>
              <label>
                Downsample longest side
                <select
                  value={e.downsample}
                  onChange={(ev) => set({ downsample: +ev.target.value })}
                >
                  {[0, 768, 1280, 1600, 2048, 2560, 4096].map((n) => (
                    <option value={n} key={n}>
                      {n ? n + " px" : "Keep original"}
                    </option>
                  ))}
                </select>
              </label>
              <small>
                Quality can decrease. Only compatible RGB images are
                recompressed when smaller.
              </small>
            </>
          )}
        </>
      )}
      {["raster", "embedded"].includes(m) && (
        <label>
          Image format
          <select
            value={e.format}
            onChange={(ev) => set({ format: ev.target.value })}
          >
            {["png", "jpg", "webp"].map((v) => (
              <option key={v} value={v}>
                {v.toUpperCase()}
              </option>
            ))}
          </select>
        </label>
      )}
      {(e.lossy || e.format !== "png") && (
        <label>
          Image quality<output>{e.quality}</output>
          <input
            type="range"
            min={1}
            max={100}
            value={e.quality}
            onChange={(ev) => set({ quality: +ev.target.value })}
          />
        </label>
      )}
      {["images", "organize", "merge"].includes(m) && (
        <>
          <label>
            {m === "images" ? "Page size" : "Blank page size"}
            <select
              value={e.paper}
              onChange={(ev) => set({ paper: ev.target.value })}
            >
              <option value="a4">A4</option>
              <option value="letter">US Letter</option>
              {m === "images" && (
                <option value="original">Image size at DPI</option>
              )}
            </select>
          </label>
          {e.paper !== "original" && check("landscape", "Landscape")}
          {m === "images" && number("margin", "Margin (pt)", 0, 200)}
        </>
      )}
      {(m === "raster" || e.paper === "original") &&
        number("dpi", "Resolution (DPI)", 36, 600)}
      {m === "stamp" && (
        <>
          {field("text", "Text watermark", "Confidential")}
          <label>
            Image watermark
            <select
              value={e.logo ?? ""}
              onChange={(ev) => set({ logo: ev.target.value || null })}
            >
              <option value="">None</option>
              {photos.map((f) => (
                <option key={f.path} value={f.path}>
                  {f.name}
                </option>
              ))}
            </select>
          </label>
          <small>
            Add a JPG, PNG or WebP alongside your PDFs. Use ASCII for new
            lettering.
          </small>
          {field("header", "Header")}
          {field("footer", "Footer")}
          {check("numbers", "Number pages")}
        </>
      )}
      {m === "crop" && (
        <>
          <div className="pdfGrid">
            {["Left", "Top", "Right", "Bottom"].map((v, i) => (
              <label key={v}>
                {v} (pt)
                <input
                  type="number"
                  min={0}
                  max={14400}
                  value={e.crop[i]}
                  onChange={(ev) =>
                    set({
                      crop: e.crop.map((n, j) =>
                        i === j ? +ev.target.value : n,
                      ),
                    })
                  }
                />
              </label>
            ))}
          </div>
          <small>
            Insets use the original page coordinates. Hidden content remains
            recoverable.
          </small>
        </>
      )}
      {m === "metadata" && (
        <>
          {check("strip", "Remove document properties and XMP")}
          {!e.strip && (
            <>
              {field("title", "Title")}
              {field("author", "Author")}
              {field("subject", "Subject")}
              {field("keywords", "Keywords")}
              <small>
                Replaces existing properties and clears XMP on all selected
                files. Empty fields are cleared.
              </small>
            </>
          )}
        </>
      )}
    </>
  )
}
export function Actions({
  pages,
  index,
  selected,
  action,
  reorder,
  pick,
  choose,
}: {
  pages: Page[]
  index: number
  selected: Set<number>
  action: (name: string) => void
  reorder: (a: number, b: number) => void
  pick: () => void
  choose: (s: Set<number>) => void
}) {
  const length = pages.length
  return (
    <>
      <div className="pdfPills">
        {["All", "Odd", "Even"].map((v, k) => (
          <button
            key={v}
            onClick={() =>
              choose(
                new Set(
                  pages.flatMap((_, i) => (!k || i % 2 === k - 1 ? [i] : [])),
                ),
              )
            }
          >
            {v}
          </button>
        ))}
        <small>{selected.size} selected</small>
      </div>
      <div className="pdfGrid">
        {(
          [
            ["Rotate", RotateCw],
            ["Duplicate", Copy],
            ["Blank", FilePlus2],
            ["Reverse", ArrowDownUp],
            ["Move up", ArrowUp],
            ["Move down", ArrowDown],
            ["Delete", Trash2],
          ] as const
        ).map(([label, Icon], i) => (
          <button
            key={label}
            disabled={
              !length ||
              [
                !selected.size,
                !selected.size || length + selected.size > 10000,
                length >= 10000,
                length < 2,
                index === 0,
                index >= length - 1,
                !selected.size || selected.size === length,
              ][i]
            }
            onClick={() =>
              i === 4 || i === 5
                ? reorder(index, index + (i === 4 ? -1 : 1))
                : action(label)
            }
          >
            <Icon />
            {label}
          </button>
        ))}
        <button onClick={pick}>
          <FilePlus2 />
          Add PDF
        </button>
      </div>
      <small>
        Drag handles to reorder. Shift selects a range. Ctrl or ⌘ toggles pages.
        Add a PDF to append its pages, then move or delete any you don’t need.
      </small>
    </>
  )
}
export function Estimate({ file, edit }: { file: Source; edit: Edit }) {
  const [trial, set] = useState<{
    edit: Edit
    message: string
    busy: boolean
  }>()
  const run = async () => {
    set({ edit, message: "Testing compression…", busy: true })
    try {
      const n = await view<number>(file.path, edit.password ?? "", {
        kind: "estimate",
        edit,
      })
      const pct = (1 - n / file.size) * 100
      set({
        edit,
        message:
          size(file.size) +
          " → " +
          size(n) +
          " · " +
          Math.abs(pct).toFixed(1) +
          "% " +
          (pct >= 0 ? "saved" : "larger"),
        busy: false,
      })
    } catch (e) {
      set({ edit, message: String(e), busy: false })
    }
  }
  return (
    <>
      <button
        className="secondary"
        disabled={trial?.busy}
        onClick={() => void run()}
      >
        Estimate savings
      </button>
      {trial?.edit === edit && <small role="status">{trial.message}</small>}
    </>
  )
}
