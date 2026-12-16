import { useState } from "react"
import { ArrowRight } from "lucide-react"
import { Button } from "@/components/ui/button"
import { type Tool } from "./catalog"
import { desktop, type Settings } from "./model"
import { Destination, type DestinationProps } from "./Workspace"

export default function Controls({
  tool,
  ready,
  run,
  settings,
  ...props
}: DestinationProps & {
  settings: Settings
  tool: Tool
  ready: boolean
  run: (value: string, report: boolean) => void
}) {
  const [value, setValue] = useState(tool === "checksum" ? "SHA-256" : "png")
  const [report, setReport] = useState(false)
  const conversion = tool === "convert"
  return (
    <section className="panel settings">
      {tool !== "info" && (
        <label className="row">
          <strong>{conversion ? "Convert to" : "Algorithm"}</strong>
          <select
            className="push"
            value={value}
            onChange={(e) => setValue(e.target.value)}
          >
            {(conversion
              ? ["png", "jpg", "webp"]
              : ["SHA-256", "SHA-1", "MD5"]
            ).map((x) => (
              <option key={x} value={x}>
                {x.toUpperCase()}
              </option>
            ))}
          </select>
        </label>
      )}
      {conversion ? (
        <p>
          Static JPG, PNG or WebP up to 64 MiB and 36 MP. Metadata is removed.
          JPEG uses a white background.
        </p>
      ) : (
        <label className="row">
          <input
            type="checkbox"
            checked={report}
            onChange={(e) => setReport(e.target.checked)}
          />
          Save a {tool === "info" ? "JSON" : "text"} report per file
        </label>
      )}
      {(conversion || report) && (
        <>
          <Destination {...props} />
          <small>
            Suffix: {settings.suffix || "none"} ·{" "}
            {settings.overwrite
              ? "Replace existing outputs for single jobs"
              : "Keep both on conflicts"}
          </small>
        </>
      )}
      <div className="row">
        {!desktop && <small>Processing requires the desktop app.</small>}
        <Button
          className="push"
          disabled={!ready || !desktop}
          onClick={() => run(value, report)}
        >
          {conversion
            ? "Convert images"
            : tool === "checksum"
              ? "Generate checksums"
              : "Inspect files"}
          <ArrowRight />
        </Button>
      </div>
    </section>
  )
}
