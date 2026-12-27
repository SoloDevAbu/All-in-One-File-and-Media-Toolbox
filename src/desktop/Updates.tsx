import { useEffect, useRef, useSyncExternalStore } from "react"
import { Channel, invoke } from "@tauri-apps/api/core"
import { Download, RefreshCw } from "lucide-react"
import { desktop, size } from "../model"
import { jobCount, jobError, writingHistory, subscribe } from "../jobs"
import "./preferences.css"

type Status = { current: string; host: string | null }
type Offer = { version: string; notes: string; bytes: number }
type State = {
  info?: Status
  offer?: Offer
  busy?: string
  progress?: number
  error?: string
  message?: string
}
let state: State = {}
const listeners = new Set<() => void>()
const watch = (fn: () => void) => {
  listeners.add(fn)
  return () => {
    listeners.delete(fn)
  }
}
function patch(values: Partial<State>) {
  state = { ...state, ...values }
  listeners.forEach((fn) => fn())
}
function notify(version = "") {
  window.dispatchEvent(new CustomEvent("update-offer", { detail: version }))
}

function request<T>(action: string, pass?: string) {
  const progress = new Channel<number>()
  progress.onmessage = (progress) => patch({ progress })
  return invoke<T>("upgrade", {
    action,
    version: state.offer?.version,
    pass,
    progress,
  })
}
let loading: Promise<void> | undefined
async function status() {
  if (!desktop || state.info) return
  await (loading ??= request<Status>("status")
    .then((info) => patch({ info }))
    .catch((e) => patch({ error: String(e) }))
    .finally(() => {
      loading = undefined
    }))
}
export async function check(automatic = false) {
  if (
    automatic &&
    (localStorage.getItem("updates.auto") !== "yes" ||
      Number(localStorage.getItem("updates.after")) > Date.now())
  )
    return
  await status()
  if (!state.info?.host || state.busy || (automatic && state.offer)) return
  patch({
    busy: "Checking…",
    offer: undefined,
    error: undefined,
    message: undefined,
  })
  notify()
  try {
    const offer = await request<Offer | null>("check")
    if (offer) {
      patch({ offer })
      notify(offer.version)
    } else patch({ message: "You’re up to date." })
  } catch (e) {
    patch({ error: String(e) })
  } finally {
    patch({ busy: undefined })
  }
}
async function install(pass: HTMLInputElement) {
  if (!state.offer || state.busy) return
  if (jobCount() || writingHistory() || jobError()) {
    patch({
      error:
        "Wait for processing and history to finish saving before installing.",
    })
    return
  }
  if (
    !confirm(
      "Install version " +
        state.offer.version +
        " and restart? Save your edits first.",
    )
  )
    return
  patch({ busy: "Downloading…", progress: 0, error: undefined })
  try {
    const attempt = request("install", pass.value.trim())
    pass.value = ""
    await attempt
  } catch (e) {
    patch({ error: String(e) })
  } finally {
    patch({ busy: undefined, progress: undefined })
  }
}
export default function Updates() {
  const { info, busy, offer, error, message, progress } = useSyncExternalStore(
    watch,
    () => state,
  )
  const active = useSyncExternalStore(subscribe, jobCount)
  const token = useRef<HTMLInputElement>(null)
  useEffect(() => {
    void status()
  }, [])
  if (!desktop) return null
  return (
    <section
      aria-label="Software updates"
      className="panel deskSettings"
      id="software-updates"
    >
      <h2>
        <RefreshCw />
        Software updates{" "}
        {info && <small className="push">v{info.current}</small>}
      </h2>
      {info?.host ? (
        <>
          <small>
            Checks contact {info.host} with this product, platform and version.
            Local tools work offline.
          </small>
          <label>
            <input
              type="checkbox"
              defaultChecked={localStorage.getItem("updates.auto") === "yes"}
              onChange={(e) =>
                localStorage.setItem(
                  "updates.auto",
                  e.target.checked ? "yes" : "no",
                )
              }
            />{" "}
            Check once after launch
          </label>
          <div className="row">
            <button
              className="link"
              disabled={!!busy}
              onClick={() => void check()}
            >
              Check for updates
            </button>
            <span role="status">
              {progress === 100 ? "Verifying and installing…" : busy || message}
            </span>
          </div>
          {progress !== undefined && (
            <progress aria-label="Update download" max="100" value={progress} />
          )}
          {offer && (
            <>
              <h3>
                Version {offer.version} · {size(offer.bytes)}
              </h3>
              <p
                style={{
                  whiteSpace: "pre-wrap",
                  overflowWrap: "anywhere",
                  maxHeight: 180,
                  overflow: "auto",
                }}
              >
                {offer.notes}
              </p>
              <label>
                One-time update pass, if required{" "}
                <input
                  ref={token}
                  type="password"
                  autoComplete="off"
                  maxLength={2048}
                  disabled={!!busy}
                />
              </label>
              {active > 0 && (
                <small>Finish queued jobs before restarting.</small>
              )}
              <div className="row">
                <button
                  className="deskSave"
                  disabled={!!busy || active > 0}
                  onClick={() => void install(token.current!)}
                >
                  <Download />
                  Install and restart
                </button>
                <button
                  className="link"
                  disabled={!!busy}
                  onClick={() => {
                    localStorage.setItem(
                      "updates.after",
                      String(Date.now() + 86400000),
                    )
                    patch({
                      offer: undefined,
                      error: undefined,
                      message: "Automatic checks paused for 24 hours.",
                    })
                    notify()
                  }}
                >
                  Remind me later
                </button>
              </div>
            </>
          )}
        </>
      ) : (
        <small>
          {info
            ? "This build has no update provider. All processing stays available offline."
            : "Reading update configuration…"}
        </small>
      )}
      {error && <p role="alert">{error}</p>}
    </section>
  )
}
