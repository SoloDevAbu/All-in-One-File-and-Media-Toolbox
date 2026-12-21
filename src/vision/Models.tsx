import { useEffect, useState } from "react"
import { invoke } from "@tauri-apps/api/core"
import { ShieldCheck } from "lucide-react"
import { desktop, size } from "../model"
type Model = {
  present: boolean
  pack: {
    id: string
    capability: string
    version: string
    bytes: number
    file: string
    optional: boolean
    sha256: string
  }
}
export default function Models({
  ocr,
  value,
  change,
}: {
  ocr: boolean
  value: string
  change: (id: string) => void
}) {
  const [models, list] = useState<Model[]>([]),
    [error, fail] = useState(""),
    [busy, pending] = useState(false)
  async function refresh(id?: string, remove = false) {
    pending(true)
    fail("")
    try {
      const all = await invoke<Model[]>("vision", {
        request: { kind: "models", id: id ?? null, remove },
      })
      list(all.filter((m) => m.pack.capability === (ocr ? "ocr" : "cutout")))
      if (remove && id === value) change(ocr ? "fast" : "compact")
    } catch (e) {
      fail(String(e))
    } finally {
      pending(false)
    }
  }
  useEffect(() => {
    if (desktop) void refresh()
  }, [])
  const ready = models.filter((m) => m.present)
  return (
    <div className="vmodels">
      <div className="row">
        <ShieldCheck />
        <strong>
          {value === "fast" || value === "compact"
            ? "Standard"
            : "High quality"}
        </strong>
        <small className="push">Offline</small>
      </div>
      {ready.length > 1 && (
        <label>
          Quality
          <select value={value} onChange={(e) => change(e.target.value)}>
            {ready.map((m) => (
              <option key={m.pack.id} value={m.pack.id}>
                {m.pack.version}
              </option>
            ))}
          </select>
        </label>
      )}
      {desktop && (
        <details>
          <summary>Manage local models</summary>
          {models.map(({ present, pack }) => (
            <div key={pack.id}>
              <strong>{pack.version}</strong>
              <small>
                {size(pack.bytes)} ·{" "}
                {present
                  ? pack.optional
                    ? "Installed"
                    : "Bundled"
                  : "Unavailable"}{" "}
                · {ocr ? "English recognition" : "Foreground extraction"}
              </small>
              {pack.optional && (
                <>
                  <small>
                    {pack.file} · SHA-256 {pack.sha256}
                  </small>
                  <button
                    className="link"
                    disabled={busy}
                    onClick={() => void refresh(pack.id, present)}
                  >
                    {present ? "Remove pack" : "Install from file"}
                  </button>
                </>
              )}
            </div>
          ))}
          <small>
            Only approved model files are accepted. Integrity is checked at
            install and on load. See VISION-NOTICES.txt in the runtime folder.
          </small>
        </details>
      )}
      {error && <small role="alert">{error}</small>}
    </div>
  )
}
