import { useState } from "react"
import { invoke, isTauri } from "@tauri-apps/api/core"
import { ArrowRight, CircleCheck, RefreshCw } from "lucide-react"
import { Button } from "@/components/ui/button"
import logo from "./logo.svg"

export default function App() {
  const [status, setStatus] = useState("Ready for a setup check")
  const desktop = isTauri()

  async function check() {
    try {
      setStatus(desktop ? await invoke<string>("check_setup") : "Browser check passed")
    } catch {
      setStatus("Desktop check failed")
    }
  }

  const passed = status.endsWith("passed")
  return (
    <main className="grid min-h-screen place-items-center p-5">
      <section className="w-full max-w-md rounded-3xl border border-black/10 bg-white p-8 text-center shadow-xl shadow-emerald-950/5 sm:p-12">
        <img className="mx-auto mb-6 size-16" src={logo} alt="" />
        <h1 className="text-2xl font-bold tracking-tight sm:text-3xl">File &amp; Media Toolbox</h1>
        <p className="mt-2 text-sm text-slate-500">{desktop ? "Desktop" : "Browser"} · Development preview</p>
        <div className="mt-8 flex items-center justify-center gap-2 border-t border-black/10 pt-6 text-sm" role="status">
          {passed && <CircleCheck className="size-4 text-emerald-600" />}
          {status}
        </div>
        <Button onClick={check} className="mt-4 w-full">
          {passed ? <>Run again <RefreshCw /></> : <>Run setup check <ArrowRight /></>}
        </Button>
      </section>
    </main>
  )
}
