import { useEffect, useState } from "react"
import { Pin, Command, Star, PanelsTopLeft, Check } from "lucide-react"
import {
  actions,
  initial,
  shortcutDefaults,
  types,
  type Preferences,
} from "./actions"
import { apply, get, supported } from "./controller"
import { desktop } from "../model"
import "./preferences.css"

const combos = ["CommandOrControl+Shift", "CommandOrControl+Alt", "Alt+Shift"]
export default function DesktopPreferences() {
  const [p, set] = useState(get),
    [busy, wait] = useState(false),
    [status, note] = useState(""),
    [error, warn] = useState("")
  const native = desktop && supported
  useEffect(() => {
    const sync = () => set(get())
    window.addEventListener("desktop-settings", sync)
    return () => window.removeEventListener("desktop-settings", sync)
  }, [])
  function update(patch: Partial<Preferences>) {
    set({ ...p, ...patch })
    warn("")
    note("")
  }
  function toggle(key: keyof Preferences, label: string, disabled = false) {
    return (
      <label className="deskChoice">
        <input
          type="checkbox"
          checked={!!p[key]}
          disabled={disabled}
          onChange={(e) => update({ [key]: e.target.checked })}
        />
        {label}
      </label>
    )
  }
  async function commit() {
    const keys = p.keys.filter(Boolean)
    if (new Set(keys).size !== keys.length) {
      warn("Shortcut conflict. Assign a different combination to each action.")
      return
    }
    wait(true)
    warn("")
    try {
      await apply(p)
      note(
        desktop
          ? "Desktop settings saved"
          : "Saved for this browser preview only",
      )
    } catch (e) {
      warn(String(e))
    } finally {
      wait(false)
    }
  }
  return (
    <section className="deskSettings panel" aria-label="Desktop integration">
      <div className="row">
        <div className="grow">
          <h2>
            <PanelsTopLeft /> Desktop integration
          </h2>
          <small>
            Use the same workflows, queue and output folder from your desktop.
          </small>
        </div>
        <button className="secondary" onClick={() => update(initial)}>
          Restore defaults
        </button>
      </div>
      <div className="deskColumns">
        <section>
          <h3>
            <Pin /> Floating Drop Zone
          </h3>
          {toggle("enabled", "Show Drop Zone")}
          {toggle("pin", "Always on top")}
          {toggle("remember", "Remember position")}
          {toggle("collapse", "Collapse after processing")}
          <label>
            Panel size
            <select
              value={p.width}
              onChange={(e) => update({ width: +e.target.value })}
            >
              {[300, 344, 408].map((v, i) => (
                <option key={v} value={v}>
                  {["Compact", "Standard", "Wide"][i]}
                </option>
              ))}
            </select>
          </label>
          <label>
            Opacity · {p.opacity}%
            <input
              aria-label="Panel opacity"
              type="range"
              min={60}
              max={100}
              step={5}
              value={p.opacity}
              onChange={(e) => update({ opacity: +e.target.value })}
            />
          </label>
        </section>
        <section>
          <h3>Background behavior</h3>
          {toggle("tray", "Keep tray or menu bar icon", !native)}
          {toggle("minimize", "Minimize to tray", !native)}
          {toggle("background", "Close to tray and keep running", !native)}
          {toggle("startup", "Launch at login", !native)}
          {toggle("notify", "Show completion banner")}
          <small>
            {native
              ? "Closing while jobs run still requires review unless background mode is on. Quit from the tray to exit."
              : "System shortcuts, login and tray controls require Windows or macOS."}
          </small>
        </section>
      </div>
      <details>
        <summary>
          <Star /> Favorite quick actions
        </summary>
        <small>
          Favorites appear first for compatible files. Star workflows in the
          Preset Library.
        </small>
        <div className="deskColumns">
          {actions.map((a) => (
            <label className="deskChoice" key={a.id}>
              <input
                type="checkbox"
                checked={p.stars.includes(a.id)}
                onChange={(e) =>
                  update({
                    stars: e.target.checked
                      ? [...p.stars, a.id]
                      : p.stars.filter((x) => x !== a.id),
                  })
                }
              />
              {a.label}
            </label>
          ))}
        </div>
      </details>
      <details>
        <summary>Default actions by file type</summary>
        {toggle(
          "automatic",
          "Automatically process compatible drops using these defaults",
        )}
        <small>
          Off by default. Only copy-producing quick actions can run
          automatically. Browse, saved presets and in-place rename always need a
          decision.
        </small>
        <div className="deskColumns">
          {types.map((t) => (
            <label key={t}>
              {t}
              <select
                value={p.defaults[t] || ""}
                onChange={(e) =>
                  update({ defaults: { ...p.defaults, [t]: e.target.value } })
                }
              >
                <option value="">Ask each time</option>
                {actions
                  .filter((a) => a.types.includes(t))
                  .map((a) => (
                    <option key={a.id} value={a.id}>
                      {a.label}
                    </option>
                  ))}
              </select>
            </label>
          ))}
        </div>
      </details>
      <details>
        <summary>
          <Command /> Global shortcuts
        </summary>
        <div className="row">
          <small>Enable only the shortcuts you need.</small>
          <button
            className="link push"
            disabled={!native}
            onClick={() => update({ keys: shortcutDefaults })}
          >
            Use recommended
          </button>
          <button
            className="link"
            disabled={!native}
            onClick={() => update({ keys: initial.keys })}
          >
            Disable all
          </button>
        </div>
        {[
          "Show or hide Toolbox",
          "Toggle Drop Zone",
          "Quick processing",
          "Processing queue",
        ].map((label, i) => (
          <label key={label}>
            {label}
            <select
              disabled={!native}
              value={p.keys[i]}
              onChange={(e) =>
                update({
                  keys: p.keys.map((x, j) => (j === i ? e.target.value : x)),
                })
              }
            >
              <option value="">Disabled</option>
              {combos.map((c) => (
                <optgroup
                  key={c}
                  label={c.replace(
                    "CommandOrControl",
                    navigator.platform.includes("Mac") ? "⌘" : "Ctrl",
                  )}
                >
                  {[..."ABCDEFGHIJKLMNOPQRSTUVWXYZ"].map((x) => (
                    <option key={x} value={c + "+" + x}>
                      {c.replace(
                        "CommandOrControl",
                        navigator.platform.includes("Mac") ? "⌘" : "Ctrl",
                      )}
                      +{x}
                    </option>
                  ))}
                </optgroup>
              ))}
            </select>
          </label>
        ))}
      </details>
      <div className="row">
        <span role={error ? "alert" : "status"}>{error || status}</span>
        <button className="deskSave push" disabled={busy} onClick={commit}>
          <Check />
          Apply desktop settings
        </button>
      </div>
    </section>
  )
}
