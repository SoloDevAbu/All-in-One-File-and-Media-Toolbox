import { invoke, convertFileSrc } from "@tauri-apps/api/core"
import {
  memo,
  useLayoutEffect,
  useEffect,
  useRef,
  useState,
  type PointerEvent,
} from "react"
import {
  Play,
  Pause,
  Volume2,
  StepBack,
  StepForward,
  Film,
  Music2,
  LoaderCircle,
} from "lucide-react"
import { desktop, type Info } from "../model"
import { dragCrop, type Box } from "../images/recipe"
import { stamp, type Meta, type Edit } from "./plan"
type Props = {
  file: Info
  meta: Meta
  e: Edit
  update: (p: Partial<Edit>) => void
  time: number
  seek: (t: number) => void
  fail: (s: string) => void
}
const request = <T,>(path: string, request: object) =>
  invoke<T>("media_view", { path, request })
const stop = (clear = false) =>
  desktop ? invoke("stop_preview", { clear }) : Promise.resolve()
function CropFrame({
  src,
  meta,
  box,
  commit,
}: {
  src: string
  meta: Meta
  box: Box
  commit: (c: Box) => void
}) {
  const drag = useRef<{
    x: number
    y: number
    handle: string
    start: Box
  } | null>(null)
  const [draft, setDraft] = useState<Box>()
  const b = draft ?? box
  const { width: w, height: h } = meta
  function move(evt: PointerEvent<HTMLDivElement>) {
    const d = drag.current
    if (!d) return
    const rect = evt.currentTarget.getBoundingClientRect()
    setDraft(
      dragCrop(
        d.start,
        d.handle,
        Math.round(((evt.clientX - d.x) * w) / rect.width),
        Math.round(((evt.clientY - d.y) * h) / rect.height),
        [w, h],
        0,
      ),
    )
  }
  return (
    <div
      className="mediaCrop"
      style={{
        aspectRatio: w + "/" + h,
        width: "min(100%, " + (w / h) * 100 + "cqh)",
      }}
      onPointerDown={(evt) => {
        const handle = (evt.target as HTMLElement).dataset.handle
        if (!handle) return
        evt.currentTarget.setPointerCapture(evt.pointerId)
        drag.current = { x: evt.clientX, y: evt.clientY, handle, start: box }
      }}
      onPointerMove={move}
      onPointerUp={() => {
        if (draft) commit(draft)
        drag.current = null
        setDraft(undefined)
      }}
      onPointerCancel={() => {
        drag.current = null
        setDraft(undefined)
      }}
    >
      <img src={src} draggable={false} alt="Crop preview" />
      <div
        className="cropBox"
        data-handle="move"
        style={{
          left: (100 * b.x) / w + "%",
          top: (100 * b.y) / h + "%",
          width: (100 * b.width) / w + "%",
          height: (100 * b.height) / h + "%",
        }}
      >
        {["nw", "ne", "se", "sw", "n", "e", "s", "w"].map((h) => (
          <span
            key={h}
            data-handle={h}
            style={{
              left: h.includes("w") ? 0 : h.includes("e") ? "100%" : "50%",
              top: h.includes("n") ? 0 : h.includes("s") ? "100%" : "50%",
              cursor: h + "-resize",
            }}
          />
        ))}
      </div>
    </div>
  )
}
const Wave = memo(function Wave({ values }: { values: number[] }) {
  const max = Math.max(1, ...values)
  const count = Math.min(220, values.length)
  return (
    <svg
      className="soundPlot"
      viewBox="0 0 880 120"
      preserveAspectRatio="none"
      aria-label="Audio waveform"
    >
      {Array.from({ length: count }, (_, i) => {
        const amp =
          (Math.max(
            ...values.slice(
              Math.floor((i * values.length) / count),
              Math.ceil(((i + 1) * values.length) / count),
            ),
          ) /
            max) *
          57
        return (
          <rect
            key={i}
            width={660 / count}
            rx="1.5"
            x={(880 * i) / count}
            y={59 - amp}
            height={amp * 2 + 2}
          />
        )
      })}
    </svg>
  )
})
export default function Monitor({
  file,
  meta,
  e,
  time,
  seek,
  update,
  fail,
}: Props) {
  const { path } = file
  const [frame, setFrame] = useState("")
  const [thumbs, setThumbs] = useState<string[]>([])
  const [wave, setWave] = useState<number[]>([])
  const [clip, setClip] = useState<{
    url: string
    at: number
    label: string
    demo: boolean
  }>()
  const [volume, setVolume] = useState(0.8)
  const [playing, setPlaying] = useState(false)
  const [loading, setLoading] = useState(false)
  const [local, setLocal] = useState("")
  const player = useRef<HTMLVideoElement>(null)
  const serial = useRef(0)
  const reading = useRef<AbortController | null>(null)
  useEffect(
    () => () => {
      if (clip?.url.startsWith("blob:")) URL.revokeObjectURL(clip.url)
    },
    [clip?.url],
  )
  const duration = meta.duration
  const width = meta.width
  const step = 1 / (meta.fps || 30)
  const windowSize = Math.min(120, duration)
  const [offset, setOffset] = useState(0)
  const end = offset + windowSize
  const fetching = useRef(false)
  const at = Math.max(0, Math.min(time, duration - step))
  const [refresh, redraw] = useState(0)
  function reset() {
    reading.current?.abort()
    serial.current++
    player.current?.pause()
    setClip(undefined)
    setLoading(false)
    setPlaying(false)
  }
  useEffect(() => {
    if (!desktop && file.local) {
      const url = URL.createObjectURL(file.local)
      setLocal(url)
      return () => URL.revokeObjectURL(url)
    }
    return () => {
      reading.current?.abort()
      serial.current++
      void stop(true)
    }
  }, [file.local])
  useEffect(() => {
    if (loading || playing || clip || !desktop || !width) return
    let valid = true
    const timer = setTimeout(() => {
      fetching.current = true
      void request<string>(path, { kind: "still", at, size: 800 })
        .then((url) => {
          if (valid) setFrame(url)
        })
        .catch((err) => {
          if (valid && !String(err).includes("Cancelled")) fail(String(err))
        })
        .finally(() => {
          if (valid) fetching.current = false
        })
    }, 110)
    return () => {
      valid = false
      clearTimeout(timer)
    }
  }, [path, at, width, playing, clip, fail, refresh, loading])
  useEffect(() => {
    if (!desktop || !duration) return
    let valid = true
    const timer = setTimeout(async () => {
      try {
        if (meta.audio.length) {
          const peaks = await request<number[]>(path, {
            kind: "wave",
            at: offset,
            length: windowSize,
            track: e.track,
          })
          if (valid) setWave(peaks)
        }
        if (width) {
          const images: string[] = []
          for (let i = 0; i < 6 && valid; i++) {
            images.push(
              await request<string>(path, {
                kind: "still",
                at: offset + (windowSize * i) / 6,
                size: 144,
              }),
            )
            if (valid) setThumbs([...images])
          }
        }
      } catch (err) {
        if (valid && !String(err).includes("Cancelled")) fail(String(err))
      }
    }, 320)
    return () => {
      valid = false
      clearTimeout(timer)
    }
  }, [
    path,
    e.track,
    offset,
    width,
    duration,
    meta.audio.length,
    windowSize,
    fail,
    refresh,
  ])
  function jump(t: number) {
    if (loading || playing || clip || fetching.current) {
      fetching.current = false
      reset()
      void stop(true)
      redraw((v) => v + 1)
    }
    const next = Math.min(duration, Math.max(0, t))
    if (next < offset || next > end)
      setOffset(
        Math.max(0, Math.min(next - windowSize / 2, duration - windowSize)),
      )
    if (!desktop && player.current) player.current.currentTime = next
    seek(next)
  }
  useEffect(() => {
    if (clip?.demo) {
      reset()
      void stop(true)
    }
  }, [e])
  async function play(demo = false, from = time) {
    if (loading) {
      reset()
      void stop(true)
      return
    }
    if (!demo && player.current && (local || clip)) {
      if (playing) {
        player.current.pause()
        return
      }
      if (!player.current.ended) {
        try {
          await player.current.play()
          return
        } catch {
          fail("Playback unavailable in this system WebView.")
          return
        }
      }
    }
    if (!desktop) return
    const id = ++serial.current
    setLoading(true)
    fail("")
    player.current?.pause()
    const start = from >= duration - 0.02 ? e.start : from
    try {
      await stop()
      if (id !== serial.current) return
      const res = await request<{ path: string; label: string }>(path, {
        kind: "clip",
        at: start,
        track: e.track,
        edit: demo ? e : null,
      })
      if (id !== serial.current) return
      let url = convertFileSrc(res.path)
      // WebKit media loaders can reject a custom scheme even when a scoped
      // asset request succeeds. Only load the capped, encoded playback proxy.
      if (/\.(webm|wav)$/i.test(res.path)) {
        const controller = new AbortController()
        reading.current = controller
        const response = await fetch(url, { signal: controller.signal })
        if (!response.ok)
          throw new Error("Preview read failed (" + response.status + ")")
        const blob = await response.blob()
        if (id !== serial.current) return
        if (blob.size > 12 * 1024 * 1024 || blob.size === 0)
          throw new Error("Invalid proxy size")
        url = URL.createObjectURL(
          blob.slice(
            0,
            blob.size,
            res.path.endsWith(".wav") ? "audio/wav" : "video/webm",
          ),
        )
      }
      setClip({
        url,
        at: demo ? e.start : start,
        label: res.label,
        demo,
      })
    } catch (err) {
      if (id === serial.current) fail(String(err))
    } finally {
      if (id === serial.current) setLoading(false)
    }
  }
  useEffect(() => {
    const p = player.current
    if (!p) return
    p.volume = volume
    if (clip) {
      void p.play().catch(() => {
        if (player.current === p)
          fail("Playback unavailable. Use the timeline to inspect frames.")
      })
    }
  }, [clip, local, fail])
  useEffect(() => {
    const quiet = () => {
      if (document.hidden) {
        reset()
        void stop(true)
      } else redraw((v) => v + 1)
    }
    document.addEventListener("visibilitychange", quiet)
    return () => document.removeEventListener("visibilitychange", quiet)
  }, [])
  useEffect(() => {
    function key(ev: KeyboardEvent) {
      if (
        (ev.target as HTMLElement)?.closest("input,select,textarea,button") ||
        ev.ctrlKey ||
        ev.metaKey
      )
        return
      switch (ev.key.toLowerCase()) {
        case " ":
          void play()
          break
        case "arrowleft":
          jump(time - step)
          break
        case "arrowright":
          jump(time + step)
          break
        case "i":
          if (time < (e.end || duration)) update({ start: time })
          break
        case "o":
          if (time > e.start) update({ end: time })
          break
        default:
          return
      }
      ev.preventDefault()
    }
    window.addEventListener("keydown", key)
    return () => window.removeEventListener("keydown", key)
  })
  const picture = clip?.url.match(/\.(gif|png)(?:\?|$)/i)
  const source = clip?.url || local
  // Stop the previous decoder on source replacement or workspace exit.
  // Reattach the same source after a development StrictMode cleanup.
  useLayoutEffect(() => {
    const video = player.current
    if (!video || !source || picture) return
    if (!video.hasAttribute("src")) video.src = source
    return () => {
      video.pause()
      video.removeAttribute("src")
      video.load()
    }
  }, [source, !!picture])
  const position = (n: number) =>
    100 * Math.min(1, Math.max(0, (n - offset) / (windowSize || 1))) + "%"
  return (
    <>
      <div className={"screen" + (!width ? " audioScreen" : "")}>
        {source && !picture && (
          <video
            ref={player}
            key={source}
            playsInline
            src={source}
            poster={frame}
            onPlay={() => setPlaying(true)}
            onPause={() => setPlaying(false)}
            onTimeUpdate={(ev) => {
              const t =
                (clip?.at ?? 0) +
                ev.currentTarget.currentTime * (clip?.demo ? e.speed : 1)
              if (t >= (e.end || duration) && !clip?.demo) {
                ev.currentTarget.pause()
                seek(e.end || duration)
                return
              }
              seek(Math.min(duration, t))
              if (t > end) setOffset(Math.min(t, duration - windowSize))
            }}
            onEnded={() => {
              if (
                clip &&
                !clip.demo &&
                clip.at + 12 < (e.end || duration) - 0.1
              )
                void play(false, clip.at + 12)
            }}
          />
        )}
        {picture && <img src={source} alt="Rendered sample" />}
        {!width && (
          <div className="waveCover">
            <Music2 />
            <Wave values={wave} />
            <strong>{file.name}</strong>
            <small>
              {meta.audio.join(" / ").toUpperCase()} · {meta.rate} Hz
            </small>
          </div>
        )}
        {!source &&
          width > 0 &&
          (frame ? (
            e.crop ? (
              <CropFrame
                src={frame}
                meta={meta}
                box={e.crop}
                commit={(crop) => update({ crop })}
              />
            ) : (
              <img src={frame} alt="Timeline frame" />
            )
          ) : (
            <Film />
          ))}
        <span className="monitorTag">
          {clip?.demo
            ? "Export sample"
            : width
              ? meta.width + " × " + meta.height
              : "Audio"}{" "}
        </span>
        {loading && (
          <button className="loadSample" onClick={() => void play()}>
            <LoaderCircle />
            Cancel preview
          </button>
        )}
        {clip && (
          <button className="backSource" onClick={() => jump(time)}>
            Back to source
          </button>
        )}
      </div>
      {clip?.demo && (
        <small className="sampleDetail">{clip.label} · Up to 4 seconds</small>
      )}
      {!!duration && (
        <>
          <div className="row transport">
            <button
              title="Previous frame (←)"
              onClick={() => jump(time - step)}
            >
              <StepBack />
            </button>
            <button
              className="play"
              title={playing ? "Pause" : "Play (Space)"}
              disabled={!!picture}
              onClick={() => void play()}
            >
              {playing ? <Pause /> : <Play />}
            </button>
            <button title="Next frame (→)" onClick={() => jump(time + step)}>
              <StepForward />
            </button>
            <strong>{stamp(time)}</strong>
            <small>/ {stamp(duration)}</small>
            <Volume2 className="push" />
            <input
              type="range"
              aria-label="Playback volume"
              min="0"
              max="1"
              step=".01"
              value={volume}
              onChange={(ev) => {
                setVolume(+ev.target.value)
                if (player.current) player.current.volume = +ev.target.value
              }}
            />
          </div>
          <div className="timeline">
            <div className="ticks">
              {[0, 0.25, 0.5, 0.75, 1].map((v) => (
                <span key={v}>
                  {windowSize < 5
                    ? stamp(offset + windowSize * v).slice(3)
                    : stamp(offset + windowSize * v).slice(0, -3)}
                </span>
              ))}
            </div>
            <div className="tracks">
              <div className="contact">
                {thumbs.map((t, i) => (
                  <img src={t} key={i} alt="" />
                ))}
              </div>
              {wave.length > 0 && <Wave values={wave} />}
              <div
                className="rangeShade"
                style={{
                  left: position(e.start),
                  width:
                    "calc(" +
                    position(e.end || duration) +
                    " - " +
                    position(e.start) +
                    ")",
                }}
              />
              <div className="playhead" style={{ left: position(time) }} />
              <input
                type="range"
                aria-label="Seek timeline"
                min={offset}
                max={end}
                step="any"
                value={Math.max(offset, Math.min(end, time))}
                onChange={(ev) => jump(+ev.target.value)}
              />
            </div>
            {duration > windowSize && (
              <input
                aria-label="Scroll timeline"
                type="range"
                min="0"
                max={duration - windowSize}
                value={offset}
                step="any"
                onChange={(ev) => setOffset(+ev.target.value)}
              />
            )}
            {!e.extra.length && !e.sequence && (
              <div className="row markers">
                <button
                  disabled={time >= (e.end || duration)}
                  onClick={() => update({ start: time })}
                >
                  In [I]
                </button>
                <button
                  disabled={time <= e.start}
                  onClick={() => update({ end: time })}
                >
                  Out [O]
                </button>
                <small>
                  {stamp(e.start)} – {stamp(e.end || duration)}
                </small>
                <button
                  className="link push"
                  onClick={() => update({ start: 0, end: 0 })}
                >
                  Full clip
                </button>
              </div>
            )}
          </div>
        </>
      )}
      {desktop && !e.extra.length && !e.sequence && (
        <button
          className="link sample"
          disabled={loading}
          onClick={() => void play(true)}
        >
          Preview export
        </button>
      )}
    </>
  )
}
