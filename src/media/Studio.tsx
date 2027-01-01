import SaveSettings from "../batch/SaveSettings"
import { useRef, useEffect, useMemo, useState } from "react"
import { invoke } from "@tauri-apps/api/core"
import {
  ArrowRight,
  SlidersHorizontal,
  Scissors,
  AudioLines,
  FolderOutput,
  RotateCcw,
} from "lucide-react"
import { tools } from "../catalog"
import { Button } from "@/components/ui/button"
import { desktop, size, type Info } from "../model"
import {
  workspaceKey,
  DropZone,
  Destination,
  type DestinationProps,
} from "../Workspace"
import { Strip } from "../images/Editor"
import { NumberField as Field, Check } from "../images/Inspector"
import { cropCenter } from "../images/recipe"
import Monitor from "./Monitor"
import {
  videoFormats,
  audioFormats,
  mux,
  codecName,
  presets,
  initial,
  isMerge,
  isSound,
  canCopyAudio,
  compatible,
  changeFormat,
  estimate,
  type Edit,
  type Meta,
} from "./plan"
import "./studio.css"
type Source = Info & { selected: boolean }
type Props = DestinationProps & {
  id: string
  files: Source[]
  busy: boolean
  pick: (folder: boolean, recursive?: boolean) => void
  toggle: (p?: string) => void
  remove: (p?: string) => void
  submit: (paths: string[], e: Edit) => void
}
const tabs = {
  Format: SlidersHorizontal,
  Edit: Scissors,
  Audio: AudioLines,
  Output: FolderOutput,
}
type Tab = keyof typeof tabs
function firstTab(id: string): Tab {
  if (
    id.endsWith("Frame") ||
    id === "audioConvert" ||
    id.endsWith("Compress") ||
    id.endsWith("Convert") ||
    ["extract", "gifVideo", "sequence", "makeGif", "videoMute"].includes(id)
  )
    return "Format"
  if (id.startsWith("audio") && !/Split|Trim|Merge|Speed/.test(id))
    return "Audio"
  return "Edit"
}
function Select({
  label,
  items,
  value,
  set,
}: {
  label: string
  items: readonly string[]
  value: string
  set: (v: string) => void
}) {
  return (
    <label>
      {label}
      <select value={value} onChange={(ev) => set(ev.target.value)}>
        {items.map((v) => (
          <option value={v} key={v}>
            {codecName[v] ?? (v.length < 6 ? v.toUpperCase() : v)}
          </option>
        ))}
      </select>
    </label>
  )
}
function useMeta(file: Source | undefined) {
  const [state, set] = useState<{ value?: Meta; error?: string }>({})
  useEffect(() => {
    let valid = true
    set({})
    if (!file) return
    if (desktop) {
      void invoke<Meta>("media_view", {
        path: file.path,
        request: { kind: "metadata" },
      })
        .then((value) => {
          if (valid) set({ value })
        })
        .catch((error) => {
          if (valid) set({ error: String(error) })
        })
      return () => {
        valid = false
      }
    }
    if (!file.local) return
    const v = document.createElement("video")
    const url = URL.createObjectURL(file.local)
    v.preload = "metadata"
    v.onloadedmetadata = () => {
      if (valid)
        set({
          value: {
            duration: v.duration,
            width: v.videoWidth,
            height: v.videoHeight,
            video: v.videoWidth ? "Video" : "",
            audio: [],
            rate: 0,
            fps: 0,
            format: file.format,
            subtitles: [],
          },
        })
    }
    v.onerror = () => {
      if (valid) set({ error: "Preview this file in the desktop app." })
    }
    v.src = url
    return () => {
      valid = false
      URL.revokeObjectURL(url)
    }
  }, [file?.path, file?.local])
  return state
}
export default function Studio({
  id,
  files,
  busy,
  toggle,
  remove,
  pick,
  submit,
  directory,
  choose,
}: Props) {
  const [resetId, bump] = useState(0)
  const [focus, setFocus] = useState("")
  const [time, seek] = useState(0)
  const [edit, set] = useState(() => initial(id))
  const panelRef = useRef<HTMLDivElement>(null)
  const [tab, open] = useState<Tab>(firstTab(id))
  useEffect(() => {
    const panel = panelRef.current
    if (panel && id === "videoWatermark" && tab === "Edit")
      panel.scrollTop = panel.scrollHeight
  }, [id, tab, resetId])
  const [err, fail] = useState("")
  const [custom, customize] = useState(false)
  const [order, reorder] = useState<string[]>([])
  const merge = isMerge(id)
  const imageOutput = edit.format === "gif" || edit.format === "png"
  const audio = isSound(id)
  const movie = !!mux(edit.format)
  const copy = edit.video === "copy"
  const paths = useMemo(() => {
    const p = new Set(
      files
        .filter((f) => f.selected && f.path !== edit.logo)
        .map((f) => f.path),
    )
    const given = order.filter((x) => p.delete(x))
    return [...given, ...p]
  }, [files, order, edit.logo])
  const file = useMemo(
    () => files.find((f) => f.path === focus) ?? files[0],
    [files, focus],
  )
  const { value: meta, error } = useMeta(file)
  const e = useMemo(
    () => ({ ...edit, extra: merge ? paths.slice(1) : [] }),
    [edit, merge, paths],
  )
  const update = (patch: Partial<Edit>) => {
    fail("")
    set((prev) => ({
      ...prev,
      ...patch,
      ...(patch.speed !== undefined && patch.speed !== 1
        ? { subtitles: false }
        : {}),
      ...(patch.audio !== undefined && patch.audio !== prev.audio
        ? { sampleRate: 0 }
        : {}),
    }))
  }
  useEffect(() => {
    seek(0)
    fail("")
  }, [file?.path])
  useEffect(() => {
    if (
      meta?.width &&
      id === "videoMute" &&
      edit.format === "mp4" &&
      edit.video === "auto" &&
      compatible("mp4", meta)
    )
      update({ video: "copy" })
    if (meta?.width && id.endsWith("Crop"))
      update({ crop: cropCenter([meta.width, meta.height], 0) })
  }, [meta, id, resetId])
  const estimateBytes =
    meta && file && !merge ? estimate(edit, meta, file.size) : null
  const subtitlesSupported =
    !!meta?.subtitles.length &&
    meta.subtitles.every((codec) => {
      if (edit.format === "mkv")
        return [
          "ass",
          "ssa",
          "subrip",
          "webvtt",
          "hdmv_pgs_subtitle",
          "dvd_subtitle",
        ].includes(codec)
      if (edit.format === "webm") return codec === "webvtt"
      return codec === "mov_text"
    })
  const ready =
    desktop &&
    !busy &&
    paths.length > 0 &&
    (!copy || compatible(edit.format, meta)) &&
    (!edit.subtitles || subtitlesSupported) &&
    (!merge ||
      (paths.length >= 2 && paths.length <= (edit.sequence ? 64 : 16))) &&
    (id !== "videoWatermark" || !!edit.logo || !!edit.text.trim()) &&
    (!edit.end || edit.end > edit.start)
  function run() {
    if (ready) submit(merge ? [paths[0]] : paths, e)
  }
  useEffect(() => {
    const key = (ev: KeyboardEvent) => {
      if (!workspaceKey(ev)) return
      if (ev.key === "Enter" && (ev.ctrlKey || ev.metaKey)) {
        ev.preventDefault()
        run()
      }
    }
    window.addEventListener("keydown", key)
    return () => window.removeEventListener("keydown", key)
  })
  const audioCodecs: string[] = [...(mux(edit.format)?.[1] ?? [])]
  if (copy && meta && canCopyAudio(edit.format, meta.audio[e.track]))
    audioCodecs.unshift("copy")
  const hasAudio = meta ? meta.audio.length > 0 : true
  const quality = Object.entries(presets).find(([, v]) =>
    audio ? v[1] === edit.audioRate : v[0] === edit.quality,
  )?.[0]
  const field = (
    key: keyof Edit,
    name: string,
    min = 0,
    max = 8192,
    step = 1,
  ) => (
    <Field
      name={name}
      min={min}
      max={max}
      step={step}
      value={Number(edit[key])}
      set={(value) => update({ [key]: value })}
    />
  )
  const check = (key: keyof Edit, name: string) => (
    <Check name={name} value={!!edit[key]} set={(v) => update({ [key]: v })} />
  )
  const dimensions = (
    <>
      <div className="boxFields">
        {field("width", "Width (px)")}
        {field("height", "Height (px)")}
      </div>
      <small>
        Zero keeps the source size or follows the other dimension
        proportionally.
      </small>
    </>
  )
  const crop = edit.crop
  const formats = audio ? audioFormats : movie ? videoFormats : [edit.format]
  const soundEdit = edit.audio !== "none" && edit.audio !== "copy"
  const rateEdit = ["mp3", "aac", "opus", "mp2"].includes(edit.audio)
  return (
    <div className="studio mediaStudio">
      <div className="desk">
        {file ? (
          <section className="studioCard">
            <div className="row sourceLine">
              <div className="grow">
                <strong title={file.name}>{file.name}</strong>
                <small>
                  {size(file.size)}{" "}
                  {meta &&
                    " · " +
                      [meta.video, ...meta.audio]
                        .filter(Boolean)
                        .join(" / ")
                        .toUpperCase()}
                  {!!meta?.fps && " · " + meta.fps.toFixed(2) + " fps"}
                </small>
              </div>
              <button
                className="link"
                onClick={() => {
                  bump((n) => n + 1)
                  set(initial(id))
                  customize(false)
                  seek(0)
                  fail("")
                  open(firstTab(id))
                }}
              >
                <RotateCcw />
                Reset
              </button>
            </div>
            {meta ? (
              <Monitor
                key={file.path + ":" + resetId}
                file={file}
                meta={meta}
                e={e}
                update={update}
                time={time}
                seek={seek}
                fail={fail}
              />
            ) : (
              <div className="screen">{error || "Reading media…"}</div>
            )}
            {err && (
              <p role="alert" className="imageError">
                {err}
              </p>
            )}
          </section>
        ) : (
          <DropZone
            compact
            hint={tools.find((t) => t.id === id)?.description}
            pick={(folder) => pick(folder, true)}
          />
        )}
        {files.length > 0 && (
          <Strip
            files={files}
            selected={files.filter((f) => f.selected).length}
            media
            focus={file?.path ?? ""}
            onFocus={setFocus}
            remove={remove}
            pick={pick}
            toggle={toggle}
          />
        )}
        {merge && (
          <section className="strip join">
            <strong>Export order</strong>
            <small>
              Choose 2–{edit.sequence ? 64 : 16}{" "}
              {edit.sequence ? "still images" : "clips"}. The first sets the
              canvas.
            </small>
            {paths.slice(0, edit.sequence ? 64 : 16).map((p, i) => (
              <div className="row" key={p}>
                <span title={p.split(/[\\/]/).pop()}>
                  {i + 1}. {p.split(/[\\/]/).pop()}
                </span>
                <button
                  disabled={!i}
                  onClick={() => {
                    const next = [...paths]
                    next.splice(i, 1)
                    next.splice(i - 1, 0, p)
                    reorder(next)
                  }}
                >
                  Move up
                </button>
              </div>
            ))}
          </section>
        )}
      </div>
      <section className="inspector">
        <nav className="inspectorTabs" aria-label="Media settings">
          {(Object.keys(tabs) as Tab[])
            .filter((k) => k !== "Audio" || !imageOutput)
            .map((k) => {
              const Icon = tabs[k]
              return (
                <button
                  key={k}
                  aria-pressed={tab === k}
                  onClick={() => open(k)}
                >
                  <Icon />
                  {k}
                </button>
              )
            })}
        </nav>
        <div className="inspectorBody" key={tab} ref={panelRef}>
          {tab === "Format" ? (
            <>
              {formats.length > 1 ? (
                <Select
                  label="Container"
                  value={edit.format}
                  items={formats}
                  set={(v) =>
                    update({
                      ...changeFormat(v),
                      ...(movie && edit.audio === "none"
                        ? { audio: "none" }
                        : {}),
                    })
                  }
                />
              ) : (
                <strong>{edit.format.toUpperCase()} export</strong>
              )}
              {movie && (
                <>
                  <Select
                    label="Video encoder"
                    value={edit.video}
                    items={mux(edit.format)[0].filter(
                      (v) =>
                        v !== "copy" ||
                        (!merge && compatible(edit.format, meta)),
                    )}
                    set={(v) => {
                      if (v === "copy")
                        update({
                          ...initial("videoConvert"),
                          format: edit.format,
                          video: v,
                          start: edit.start,
                          end: edit.end,
                          parts: edit.parts,
                          audio:
                            audioCodecs.includes("none") &&
                            (!hasAudio || edit.audio === "none")
                              ? "none"
                              : canCopyAudio(
                                    edit.format,
                                    meta?.audio[edit.track] ?? "",
                                  )
                                ? "copy"
                                : audioCodecs[0],
                          track: edit.track,
                          mode: edit.mode,
                          pattern: edit.pattern,
                        })
                      else
                        update({
                          video: v,
                          audio:
                            edit.audio === "copy"
                              ? mux(edit.format)[1][0]
                              : edit.audio,
                        })
                    }}
                  />
                  {copy ? (
                    <small>
                      Fast stream copy starts at a nearby keyframe. Selecting it
                      resets filters. Choose an encoder to cut on the decoded
                      frame.
                    </small>
                  ) : (
                    <small>
                      Re-encoding cuts on decoded frames. Hardware choices fall
                      back to MPEG-4 software if unavailable.
                    </small>
                  )}
                  {hasAudio && (
                    <Select
                      label="Audio codec"
                      items={audioCodecs}
                      value={edit.audio}
                      set={(v) => update({ audio: v })}
                    />
                  )}
                </>
              )}
              {((movie && !copy) || (audio && rateEdit)) && (
                <>
                  <Select
                    label="Quality preset"
                    value={custom || !quality ? "Custom" : quality}
                    items={[...Object.keys(presets), "Custom"]}
                    set={(v) => {
                      customize(v === "Custom")
                      if (v !== "Custom") {
                        const [q, r] = presets[v as keyof typeof presets]
                        update({
                          quality: q,
                          audioRate: r,
                          bitrate: 0,
                          targetMb: 0,
                          ...(movie && v === "Social Media"
                            ? { width: 1080, height: 0, fps: 30 }
                            : {}),
                        })
                      }
                    }}
                  />
                  {movie && (
                    <>
                      <label>
                        Quality <output>{edit.quality}</output>
                        <input
                          type="range"
                          min="1"
                          max="100"
                          value={edit.quality}
                          onChange={(ev) => {
                            customize(true)
                            update({
                              quality: +ev.target.value,
                              bitrate: 0,
                              targetMb: 0,
                            })
                          }}
                        />
                      </label>
                      {field("targetMb", "Target size (MB)", 0, 100000, 0.01)}
                      {!edit.targetMb &&
                        field("bitrate", "Video bitrate (kbps)", 0, 200000)}
                      <small>
                        {edit.targetMb
                          ? "Size targeting overrides quality. If the target is missed, no file is saved."
                          : "Set a bitrate to override quality. Zero uses the quality slider."}
                      </small>
                    </>
                  )}
                  {audio && field("audioRate", "Audio bitrate (kbps)", 32, 320)}
                </>
              )}
              {e.format === "gif" && (
                <>
                  {field("colors", "Palette colors", 4, 256)}
                  {check("dither", "Dither gradients")}
                  {field("loops", "Repeat count", -1, 65535)}
                  <small>
                    0 loops forever. −1 plays once. Transparency uses one
                    palette entry.
                  </small>
                  {field(
                    "fps",
                    "Frames per second",
                    edit.sequence ? 1 : 0,
                    120,
                    0.1,
                  )}
                  {!edit.sequence && (
                    <small>Zero preserves source timing.</small>
                  )}
                  {dimensions}
                </>
              )}
              {edit.format === "png" && (
                <>
                  <button
                    className="link"
                    onClick={() => update({ start: time, end: 0 })}
                  >
                    Use current frame · {time.toFixed(2)} s
                  </button>
                  {dimensions}
                </>
              )}
            </>
          ) : tab === "Edit" ? (
            <>
              {!merge && (
                <>
                  <div className="boxFields">
                    {field("start", "Start (s)", 0, 604800, 0.001)}
                    {edit.format !== "png" &&
                      field("end", "End (s)", 0, 604800, 0.001)}
                  </div>
                  {edit.format !== "png" && (
                    <>
                      <small>
                        End at zero uses the entire remaining duration. Use I
                        and O to mark the selection.
                      </small>
                      {field("parts", "Split into equal parts", 1, 64)}
                    </>
                  )}
                </>
              )}
              {copy ? (
                <small>
                  Stream copy uses keyframes. Select a video encoder in Format
                  for precise cuts and filters.
                </small>
              ) : (
                <>
                  {edit.format !== "png" &&
                    field("speed", "Playback speed (×)", 0.5, 2, 0.05)}
                  {!audio && (
                    <>
                      {dimensions}
                      {movie && (
                        <>
                          {field("fps", "Frame rate (fps)", 0, 120, 0.1)}
                          <small>
                            0 keeps source timing. MPEG defaults to 25 fps.
                          </small>
                        </>
                      )}
                      <Check
                        name="Crop on export"
                        value={!!crop}
                        set={(v) =>
                          update({
                            crop: v
                              ? cropCenter(
                                  [meta?.width || 640, meta?.height || 360],
                                  0,
                                )
                              : null,
                          })
                        }
                      />
                      {crop && (
                        <>
                          <small>
                            Drag the crop area or its handles on a paused source
                            frame.
                          </small>
                          <div className="boxFields">
                            {(["x", "y", "width", "height"] as const).map(
                              (k) => (
                                <Field
                                  key={k}
                                  name={"Crop " + k}
                                  value={crop[k]}
                                  min={k === "x" || k === "y" ? 0 : 2}
                                  set={(v) =>
                                    update({ crop: { ...crop, [k]: v } })
                                  }
                                />
                              ),
                            )}
                          </div>
                        </>
                      )}
                      <Select
                        label="Rotation (°)"
                        items={["0", "90", "180", "270"]}
                        value={String(edit.rotation)}
                        set={(v) => update({ rotation: +v })}
                      />
                      {check("flipX", "Flip horizontally")}
                      {check("flipY", "Flip vertically")}
                      <label>
                        Text watermark
                        <input
                          maxLength={80}
                          placeholder="Printable ASCII"
                          value={edit.text}
                          onChange={(ev) =>
                            update({ text: ev.target.value, logo: null })
                          }
                        />
                      </label>
                      <label>
                        Image watermark
                        <select
                          value={edit.logo ?? ""}
                          onChange={(ev) =>
                            update({ text: "", logo: ev.target.value || null })
                          }
                        >
                          <option value="">None</option>
                          {files
                            .filter((f) => f.image)
                            .map((f) => (
                              <option key={f.path} value={f.path}>
                                {f.name}
                              </option>
                            ))}
                        </select>
                      </label>
                      <small>
                        Add a PNG or JPEG with the Add button. The watermark is
                        excluded from the export list.
                      </small>
                    </>
                  )}
                </>
              )}
            </>
          ) : tab === "Audio" ? (
            <>
              {hasAudio ? (
                <>
                  {movie && (
                    <Select
                      label="Audio codec"
                      items={audioCodecs}
                      value={edit.audio}
                      set={(v) => update({ audio: v })}
                    />
                  )}
                  {!!meta?.audio.length && (
                    <label>
                      Audio track
                      <select
                        value={edit.track}
                        onChange={(ev) => update({ track: +ev.target.value })}
                      >
                        {meta.audio.map((a, i) => (
                          <option key={i} value={i}>
                            {i + 1} · {a.toUpperCase()}
                          </option>
                        ))}
                      </select>
                    </label>
                  )}
                  {soundEdit && (
                    <>
                      {rateEdit &&
                        field("audioRate", "Audio bitrate (kbps)", 32, 320)}
                      {check("normalize", "Normalize loudness to −16 LUFS")}
                      {field("gain", "Gain (dB)", -60, 24, 0.1)}
                      <div className="boxFields">
                        {field("fadeIn", "Fade in (s)", 0, 600, 0.01)}
                        {field("fadeOut", "Fade out (s)", 0, 600, 0.01)}
                      </div>
                      <label>
                        Sample rate
                        <select
                          value={edit.sampleRate}
                          onChange={(ev) =>
                            update({ sampleRate: +ev.target.value })
                          }
                        >
                          <option value={0}>Automatic</option>
                          {(edit.audio === "opus"
                            ? [8000, 16000, 24000, 48000]
                            : edit.audio === "mp2"
                              ? [32000, 44100, 48000]
                              : [
                                  8000,
                                  16000,
                                  22050,
                                  24000,
                                  32000,
                                  44100,
                                  48000,
                                  ...(edit.audio === "mp3" ? [] : [96000]),
                                ]
                          ).map((r) => (
                            <option value={r} key={r}>
                              {r} Hz
                            </option>
                          ))}
                        </select>
                      </label>
                      <label>
                        Channels
                        <select
                          value={edit.channels}
                          onChange={(ev) =>
                            update({ channels: +ev.target.value })
                          }
                        >
                          <option value={0}>Automatic</option>
                          <option value={1}>Mono</option>
                          <option value={2}>Stereo</option>
                        </select>
                      </label>
                    </>
                  )}
                </>
              ) : (
                <small>No audio stream detected.</small>
              )}
            </>
          ) : (
            <>
              <Destination directory={directory} choose={choose} />
              <SaveSettings operation={{ tool: "media", edit: e }} />
              <label>
                Filename pattern
                <input
                  value={edit.pattern}
                  maxLength={88}
                  onChange={(ev) => update({ pattern: ev.target.value })}
                />
              </label>
              <div className="tokens">
                {["{name}", "{n}", "{format}", "{suffix}"].map((t) => (
                  <button
                    key={t}
                    onClick={() => update({ pattern: edit.pattern + t })}
                  >
                    {t}
                  </button>
                ))}
              </div>
              <label>
                Processing mode
                <select
                  value={edit.mode}
                  onChange={(ev) => update({ mode: ev.target.value })}
                >
                  <option value="balanced">Balanced</option>
                  <option value="performance">Performance</option>
                  <option value="power">Power Saver</option>
                </select>
              </label>
              {meta?.subtitles.length &&
              movie &&
              !merge &&
              edit.speed === 1 &&
              ["mp4", "mkv", "m4v", "mov", "webm"].includes(edit.format) ? (
                <>
                  {subtitlesSupported &&
                    check("subtitles", "Copy subtitle tracks")}
                  <small>
                    {meta.subtitles.join(", ")} ·{" "}
                    {subtitlesSupported
                      ? "Compatible subtitle tracks"
                      : "Subtitle copy unavailable in this container"}
                  </small>
                </>
              ) : null}
              <small>
                Existing files are always preserved. Only the selected audio
                track is exported. Subtitles are omitted unless enabled.
              </small>
            </>
          )}
        </div>
        <div className="exportAction">
          <button className="link" onClick={() => open("Output")}>
            <FolderOutput />
            <span>{directory ?? "Same folder as each input"}</span>
          </button>
          <small>
            {estimateBytes && file
              ? "Est. " +
                size(estimateBytes) +
                " · " +
                Math.abs((1 - estimateBytes / file.size) * 100).toFixed(0) +
                "% " +
                (estimateBytes < file.size ? "smaller" : "larger")
              : paths.length + " selected · " + e.format.toUpperCase()}
          </small>
          <Button disabled={!ready} title="Export (Ctrl/⌘ Enter)" onClick={run}>
            {merge ? "Join & export" : "Export " + e.format.toUpperCase()}
            {!merge && paths.length > 1 ? " (" + paths.length + ")" : ""}
            <ArrowRight />
          </Button>
          {!desktop && (
            <small>
              Export and processed previews require the desktop app.
            </small>
          )}
        </div>
      </section>
    </div>
  )
}
