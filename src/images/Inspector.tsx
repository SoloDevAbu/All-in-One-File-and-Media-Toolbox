import { useState } from "react"
import {
  FlipHorizontal,
  FlipVertical,
  RotateCw,
  RotateCcw,
  LockKeyhole,
  UnlockKeyhole,
} from "lucide-react"
import {
  compression,
  updateCodec,
  presets,
  formats,
  resizeDefaults,
  cropCenter,
  clamp,
  type Recipe,
  type Dimensions,
  type Resize,
  type Format,
  type Box,
} from "./recipe"

type Change = (patch: Partial<Recipe>) => void
type Props = { edit: Recipe; update: Change }
export function Check({
  name,
  value,
  set,
}: {
  name: string
  value: boolean
  set: (v: boolean) => void
}) {
  return (
    <label className="check">
      <input
        type="checkbox"
        checked={value}
        onChange={(e) => set(e.target.checked)}
      />
      {name}
    </label>
  )
}
export function NumberField({
  name,
  value,
  set,
  min = 1,
  max = 16384,
  step = 1,
}: {
  name: string
  value: number
  set: (n: number) => void
  min?: number
  max?: number
  step?: number
}) {
  const [draft, setDraft] = useState<string>()
  return (
    <label>
      {name}
      <input
        type="number"
        min={min}
        max={max}
        step={step}
        value={draft ?? value}
        onChange={(e) => {
          const v = e.currentTarget
          setDraft(v.value)
          if (v.value && v.validity.valid) set(v.valueAsNumber)
        }}
        onBlur={() => setDraft(undefined)}
        onKeyDown={(e) => {
          if (e.key === "Enter") e.currentTarget.blur()
        }}
      />
    </label>
  )
}
export function Encoding({ edit, update }: Props) {
  const [custom, setCustom] = useState(false)
  const { format, quality, lossless, background } = edit
  const switchable = format === "avif" || format === "webp"
  const lossy = format === "jpg" || (switchable && !lossless)
  const tags =
    format === "png" ||
    format === "jpg" ||
    format === "avif" ||
    (format === "webp" && lossless)
  const name = Object.entries(compression).find(([, v]) => v === quality)?.[0]
  return (
    <>
      <label>
        Output format
        <select
          value={format}
          onChange={(e) => update(updateCodec(edit, e.target.value as Format))}
        >
          {formats.map((f) => (
            <option key={f} value={f}>
              {f.toUpperCase()}
            </option>
          ))}
        </select>
      </label>
      {switchable && (
        <div className="segments">
          {[false, true].map((value) => (
            <button
              key={String(value)}
              aria-pressed={lossless === value}
              onClick={() => update(updateCodec(edit, format, value))}
            >
              {value ? "Lossless" : "Lossy"}
            </button>
          ))}
        </div>
      )}
      {lossy && (
        <>
          <label>
            Compression preset
            <select
              value={custom || !name ? "Custom" : name}
              onChange={(e) => {
                const v = e.target.value
                setCustom(v === "Custom")
                if (v !== "Custom")
                  update({
                    quality: compression[v as keyof typeof compression],
                    optimize: v !== "Maximum Quality",
                    targetKb: null,
                  })
              }}
            >
              {[...Object.keys(compression), "Custom"].map((p) => (
                <option key={p}>{p}</option>
              ))}
            </select>
          </label>
          <label>
            Quality <output>{quality}</output>
            <input
              aria-label="Quality"
              type="range"
              min="1"
              max="100"
              value={quality}
              onChange={(e) => {
                setCustom(true)
                update({ quality: +e.target.value })
              }}
            />
          </label>
        </>
      )}
      {(format === "png" || lossy) && (
        <Check
          name="Automatic optimization"
          value={edit.optimize}
          set={(optimize) => update({ optimize })}
        />
      )}
      {edit.optimize && lossy && !edit.targetKb && (
        <small>Can lower quality by up to 12 points to reduce file size.</small>
      )}
      <Check
        name="Target file size"
        value={edit.targetKb !== null}
        set={(on) => update({ targetKb: on ? 250 : null })}
      />
      {edit.targetKb !== null && (
        <>
          <NumberField
            name="Maximum size (KiB)"
            max={163840}
            value={edit.targetKb}
            set={(targetKb) => update({ targetKb })}
          />
          <small>
            {lossy
              ? "Searches up to the selected quality."
              : "Lossless output may exceed your target."}{" "}
            No file is saved if the target is missed.
          </small>
        </>
      )}
      {format !== "jpg" && (
        <Check
          name="Keep transparency"
          value={!background}
          set={(on) => update({ background: on ? null : [255, 255, 255] })}
        />
      )}
      {background && (
        <label className="check">
          Background
          <input
            type="color"
            value={
              "#" +
              background.map((c) => c.toString(16).padStart(2, "0")).join("")
            }
            onChange={(e) =>
              update({
                background: e.target.value
                  .slice(1)
                  .match(/../g)!
                  .map((v) => parseInt(v, 16)),
              })
            }
          />
        </label>
      )}
      {format === "jpg" && (
        <small>JPEG flattens transparency onto this color.</small>
      )}
      {format === "ico" && <small>Single icon up to 256 × 256 pixels.</small>}
      {format === "avif" && (
        <small>AVIF export supports up to 12 MP and can take longer.</small>
      )}
      <details>
        <summary>Metadata & color</summary>
        {tags && (
          <Check
            name="Keep EXIF metadata"
            value={edit.keepExif}
            set={(keepExif) => update({ keepExif })}
          />
        )}
        {(tags || format === "tiff") && (
          <Check
            name="Retain ICC profile"
            value={edit.keepProfile}
            set={(keepProfile) => update({ keepProfile })}
          />
        )}
        <small>
          8-bit output. Orientation is applied. Unselected or unsupported tags
          are removed. No color space conversion.
        </small>
      </details>
    </>
  )
}

export function Sizing({ edit, update }: Props) {
  const r = edit.resize
  const set = (patch: Partial<Resize>) =>
    update({ resize: { ...resizeDefaults, ...r, ...patch } })
  const [ratio, setRatio] = useState<number | null>(null)
  return (
    <>
      <Check
        name="Resize on export"
        value={!!r}
        set={(on) => update({ resize: on ? resizeDefaults : null })}
      />
      {r && (
        <>
          <label>
            Size preset
            <select
              value={
                presets.find(
                  ([, w, h]) => w === r.width && h === r.height,
                )?.[0] ?? "Custom"
              }
              onChange={(e) => {
                const preset = presets.find(([name]) => name === e.target.value)
                if (preset) {
                  setRatio(null)
                  set({ width: preset[1], height: preset[2], mode: "fit" })
                }
              }}
            >
              <option disabled>Custom</option>
              {presets.map(([name, w, h]) => (
                <option key={name} value={name}>
                  {name} · {w} × {h}
                </option>
              ))}
            </select>
          </label>
          <label>
            Resize mode
            <select
              value={r.mode}
              onChange={(e) => set({ mode: e.target.value as Resize["mode"] })}
            >
              <option value="fit">Fit within bounds</option>
              <option value="fill">Fill & center crop</option>
              <option value="exact">Exact dimensions</option>
              <option value="percent">Percentage</option>
            </select>
          </label>
          {r.mode === "percent" ? (
            <NumberField
              name="Scale (%)"
              min={0.1}
              max={1000}
              step={0.1}
              value={r.percent}
              set={(percent) => set({ percent })}
            />
          ) : (
            <>
              <div className="dimPair">
                <NumberField
                  name={r.mode === "fit" ? "Max width" : "Width"}
                  value={r.width}
                  set={(width) =>
                    set({
                      width,
                      ...(ratio
                        ? { height: clamp(Math.round(width / ratio), 1, 16384) }
                        : {}),
                    })
                  }
                />
                <button
                  title={ratio ? "Unlock aspect ratio" : "Lock aspect ratio"}
                  aria-pressed={!!ratio}
                  onClick={() => setRatio(ratio ? null : r.width / r.height)}
                >
                  {ratio ? <LockKeyhole /> : <UnlockKeyhole />}
                </button>
                <NumberField
                  name={r.mode === "fit" ? "Max height" : "Height"}
                  value={r.height}
                  set={(height) =>
                    set({
                      height,
                      ...(ratio
                        ? { width: clamp(Math.round(height * ratio), 1, 16384) }
                        : {}),
                    })
                  }
                />
              </div>
              <small>
                {
                  {
                    fit: "Preserve proportions within both limits.",
                    fill: "Crop the center to match these proportions.",
                    exact: "Stretch to the specified pixel dimensions.",
                  }[r.mode]
                }
              </small>
            </>
          )}
          <Check
            name="Prevent upscaling"
            value={r.noUpscale}
            set={(noUpscale) => set({ noUpscale })}
          />
          <small>Lanczos3 resampling · Up to 36 megapixels</small>
        </>
      )}
    </>
  )
}
export function Transform({
  edit,
  update,
  dimensions,
  ratio,
  setRatio,
  onCrop,
  onResult,
}: Props & {
  dimensions?: Dimensions
  ratio: number
  setRatio: (r: number) => void
  onCrop: () => void
  onResult: () => void
}) {
  const c = edit.crop
  const [w, h] = dimensions ?? [1, 1]
  function field(key: keyof Box, v: number) {
    if (!c) return
    const next = { ...c, [key]: v }
    if (ratio && key === "width")
      next.height = Math.max(1, Math.round(v / ratio))
    if (ratio && key === "height")
      next.width = Math.max(1, Math.round(v * ratio))
    if (next.width + next.x <= w && next.height + next.y <= h) {
      onCrop()
      update({ crop: next })
    }
  }
  function rotate(angle: number) {
    onResult()
    update({ angle: Math.round((((angle + 540) % 360) - 180) * 10) / 10 })
  }
  return (
    <>
      <strong>Crop area</strong>
      {dimensions ? (
        <>
          <Check
            name="Crop on export"
            value={!!c}
            set={(on) => {
              if (on) onCrop()
              else onResult()
              update({ crop: on ? cropCenter(dimensions, ratio) : null })
            }}
          />
          {c && (
            <>
              <label>
                Aspect ratio
                <select
                  value={ratio}
                  onChange={(e) => {
                    const value = +e.target.value
                    setRatio(value)
                    onCrop()
                    update({ crop: cropCenter(dimensions, value) })
                  }}
                >
                  <option value={0}>Freeform</option>
                  <option value={1}>1:1 · Square</option>
                  <option value={4 / 3}>4:3</option>
                  <option value={3 / 2}>3:2</option>
                  <option value={16 / 9}>16:9 · Landscape</option>
                  <option value={9 / 16}>9:16 · Portrait</option>
                </select>
              </label>
              <div className="boxFields">
                {(["x", "y", "width", "height"] as const).map((k) => (
                  <NumberField
                    key={k}
                    name={k[0].toUpperCase() + k.slice(1)}
                    value={c[k]}
                    min={k === "x" || k === "y" ? 0 : 1}
                    max={
                      {
                        x: w - c.width,
                        y: h - c.height,
                        width: w - c.x,
                        height: h - c.y,
                      }[k]
                    }
                    set={(v) => field(k, v)}
                  />
                ))}
              </div>
              <button className="link" onClick={onCrop}>
                Edit crop on image
              </button>
            </>
          )}
        </>
      ) : (
        <small>Add an image to set the crop.</small>
      )}
      <strong>Rotate & flip</strong>
      <div className="quickActions">
        <button title="Rotate left 90°" onClick={() => rotate(edit.angle - 90)}>
          <RotateCcw />
        </button>
        <button
          title="Rotate right 90°"
          onClick={() => rotate(edit.angle + 90)}
        >
          <RotateCw />
        </button>
        <button title="Rotate 180°" onClick={() => rotate(edit.angle + 180)}>
          180°
        </button>
        <button
          title="Flip horizontally"
          aria-pressed={edit.flipX}
          onClick={() => {
            onResult()
            update({ flipX: !edit.flipX })
          }}
        >
          <FlipHorizontal />
        </button>
        <button
          title="Flip vertically"
          aria-pressed={edit.flipY}
          onClick={() => {
            onResult()
            update({ flipY: !edit.flipY })
          }}
        >
          <FlipVertical />
        </button>
      </div>
      <NumberField
        name="Angle (degrees)"
        value={edit.angle}
        set={rotate}
        min={-360}
        max={360}
        step={0.1}
      />
      <label>
        Straighten
        <input
          type="range"
          min="-45"
          max="45"
          step=".1"
          value={edit.angle - Math.round(edit.angle / 90) * 90}
          onChange={(e) =>
            rotate(Math.round(edit.angle / 90) * 90 + Number(e.target.value))
          }
        />
      </label>
      <small>
        Crop coordinates use the oriented source. Rotation expands the canvas.
      </small>
    </>
  )
}
