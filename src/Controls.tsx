import SaveSettings from "./batch/SaveSettings"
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

  return (
    <section className="panel settings">
      {tool !== "info" && (
        <label className="row">
          <strong>Algorithm</strong>
          <select
            className="push"
            value={value}
            onChange={(e) => setValue(e.target.value)}
          >
            {["SHA-256", "SHA-1", "MD5"].map((x) => (
              <option key={x} value={x}>
                {x.toUpperCase()}
              </option>
            ))}
          </select>
        </label>
      )}
      <label className="row">
        <input
          type="checkbox"
          checked={report}
          onChange={(e) => setReport(e.target.checked)}
        />
        Save a {tool === "info" ? "JSON" : "text"} report per file
      </label>
      <SaveSettings
        operation={
          tool === "info"
            ? { tool: "info" }
            : { tool: "checksum", algorithm: value }
        }
      />
      {report && (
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
          {tool === "checksum" ? "Generate checksums" : "Inspect files"}
          <ArrowRight />
        </Button>
      </div>
    </section>
  )
}
