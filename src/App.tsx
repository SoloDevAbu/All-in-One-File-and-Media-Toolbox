import { useEffect, useRef, useState } from "react"
import { invoke } from "@tauri-apps/api/core"
import { listen } from "@tauri-apps/api/event"
import {
  ArrowUpRight,
  ArrowLeft,
  LayoutGrid,
  Layers3,
  PanelLeft,
  ListVideo,
  History,
  Settings2,
  Search,
  X,
  ShieldCheck,
  Sun,
  Moon,
  Monitor,
  Clock3,
} from "lucide-react"
import { tools, upcoming, categories, matches, type Tool } from "./catalog"
import {
  active,
  browserFiles,
  defaults,
  desktop,
  themes,
  useLocal,
  validSettings,
  type Selection,
  type Options,
  type Job,
  type Info,
} from "./model"
import { Preferences, Controls, Jobs, DropZone, FilesPanel } from "./Workspace"

type Page =
  | "Dashboard"
  | "Processing History"
  | "Settings"
  | "Processing Queue"
  | Tool
  | number
type Input = Info & { selected: boolean }
export function mergeFiles(current: Input[], incoming: Info[]) {
  const map = new Map(current.map((f) => [f.path, f]))
  for (const file of incoming) map.set(file.path, { ...file, selected: true })
  return [...map.values()]
}

export default function App() {
  const [page, setPage] = useState<Page>("Dashboard")
  const [query, setQuery] = useState("")
  const [filter, setFilter] = useState("")
  const [collapsed, setCollapsed] = useState(() => window.innerWidth < 900)
  const [drag, setDrag] = useState(false)
  const [files, setFiles] = useState<Input[]>([])
  const [jobs, setJobs] = useState<Job[]>([])
  const [history, setHistory, historyError] = useLocal<Job[]>(
    "history.v1",
    [],
    Array.isArray,
  )
  const [settings, change, settingsError] = useLocal(
    "settings.v1",
    defaults,
    validSettings,
  )
  const [directory, setDirectory] = useState<string | null>(null)
  const [error, setError] = useState("")
  const search = useRef<HTMLInputElement>(null)
  const browse = useRef<HTMLInputElement>(null)
  const folder = useRef<HTMLInputElement>(null)
  const main = useRef<HTMLElement>(null)
  const selected = files.filter((f) => f.selected)
  const tool = tools.find((t) => t.id === page)
  const isHome = page === "Dashboard"
  const isCategory = typeof page === "number"
  const searching = !!query.trim()
  const ThemeIcon = { Light: Sun, Dark: Moon, System: Monitor }[settings.theme]
  const available = tools.filter((t) =>
    searching ? matches(query, t) : !isCategory || t.category === page,
  )
  const later = upcoming.filter((t) =>
    searching ? matches(query, t) : !isCategory || t.category === page,
  )
  const count = jobs.filter(active).length

  function go(next: Page) {
    setError("")
    setPage(next)
    setQuery("")
    main.current?.scrollTo?.(0, 0)
  }
  function receive({ files: incoming, errors }: Selection) {
    if (incoming.length) {
      setFiles((old) => mergeFiles(old, incoming))
      setQuery("")
      setPage((p) => (tools.some((t) => t.id === p) ? p : "Dashboard"))
    }
    setError(errors.join(" · "))
    setDrag(false)
  }
  const fail = (e: unknown) => setError(String(e))
  useEffect(() => {
    if (folder.current) folder.current.setAttribute("webkitdirectory", "")
    const shortcut = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "k") {
        e.preventDefault()
        search.current?.focus()
      }
      if (e.key === "Escape") setQuery("")
    }
    window.addEventListener("keydown", shortcut)
    const listeners = desktop
      ? [
          listen("busy", () => {
            go("Processing Queue")
            setError("Wait for running jobs or cancel them before closing.")
          }),
          listen<boolean>("dragging", (e) => setDrag(e.payload)),
          listen<Selection>("selection", (e) => receive(e.payload)),
          listen<Job>("job", ({ payload: j }) => {
            setJobs((old) =>
              [j, ...old.filter((x) => x.id !== j.id)]
                .sort((a, b) => b.id - a.id)
                .filter((item, i) => i < 200 || active(item)),
            )
            if (!active(j))
              setHistory((old) =>
                [
                  { ...j, id: Math.max(Date.now(), (old[0]?.id ?? 0) + 1) },
                  ...old,
                ].slice(0, 50),
              )
          }),
        ]
      : []
    if (desktop)
      invoke<string | null>("output_directory").then(setDirectory).catch(fail)
    return () => {
      window.removeEventListener("keydown", shortcut)
      for (const listener of listeners) void listener.then((stop) => stop())
    }
  }, [])
  useEffect(() => {
    if (desktop) invoke("configure", { limit: settings.limit }).catch(fail)
  }, [settings.limit])
  function pick(isFolder: boolean) {
    if (desktop)
      invoke<Selection>("choose_inputs", { folder: isFolder })
        .then(receive)
        .catch(fail)
    else (isFolder ? folder : browse).current?.click()
  }
  const destination = {
    directory,
    choose: (reset: boolean) =>
      invoke<string | null>("choose_output", { reset })
        .then(setDirectory)
        .catch(fail),
  }
  async function submit(paths: string[], options: Options) {
    try {
      await invoke("submit", { paths, options })
      go("Processing Queue")
    } catch (e) {
      fail(e)
    }
  }
  function run(value: string, report: boolean) {
    if (!tool) return
    const operation: Options["operation"] =
      tool.id === "checksum"
        ? { tool: "checksum", algorithm: value }
        : tool.id === "convert"
          ? { tool: "convert", format: value }
          : { tool: "info" }
    void submit(
      selected.map((f) => f.path),
      {
        operation,
        report,
        directory: report || tool.id === "convert" ? directory : null,
        suffix: settings.suffix,
        overwrite: settings.overwrite && selected.length === 1,
      },
    )
  }
  function nav(p: Page, label: string, Icon: typeof Search) {
    return (
      <button
        key={p}
        title={label}
        aria-label={label}
        aria-current={!searching && page === p ? "page" : undefined}
        onClick={() => go(p)}
      >
        <Icon />
        <span>{label}</span>
        {p === "Processing Queue" && count > 0 && <b>{count}</b>}
      </button>
    )
  }
  const title = searching
    ? "Search results"
    : isCategory
      ? categories[page].name
      : (tool?.title ?? page)
  const historyPage = page === "Processing History"
  return (
    <div
      className={
        "app theme-" + settings.theme + (collapsed ? " collapsed" : "")
      }
      onDragOver={(e) => {
        e.preventDefault()
        setDrag(true)
      }}
      onDragLeave={(e) => {
        if (!e.relatedTarget) setDrag(false)
      }}
      onDrop={(e) => {
        e.preventDefault()
        setDrag(false)
        if (!desktop) receive(browserFiles([...e.dataTransfer.files]))
      }}
    >
      <aside>
        <div className="brand">
          <div>
            <Layers3 />
          </div>
          <span>Toolbox</span>
        </div>
        <nav>
          {nav("Dashboard", "Dashboard", LayoutGrid)}
          {nav("Processing Queue", "Processing Queue", ListVideo)}
          <div className="navLabel">Tool categories</div>
          {!collapsed && (
            <div className="filter">
              <Search />
              <input
                placeholder="Filter categories"
                aria-label="Filter categories"
                value={filter}
                onChange={(e) => setFilter(e.target.value)}
              />
              {filter && (
                <button title="Clear filter" onClick={() => setFilter("")}>
                  <X />
                </button>
              )}
            </div>
          )}
          {categories.map(({ name, icon }, i) =>
            collapsed || name.toLowerCase().includes(filter.toLowerCase())
              ? nav(i, name, icon)
              : null,
          )}
        </nav>
        <footer>
          {nav("Processing History", "Processing History", History)}
          {nav("Settings", "Settings", Settings2)}
        </footer>
      </aside>
      <div className="body">
        <header>
          <button
            title={collapsed ? "Expand sidebar" : "Collapse sidebar"}
            onClick={() => setCollapsed(!collapsed)}
          >
            <PanelLeft />
          </button>
          <div className="search">
            <Search />
            <input
              ref={search}
              aria-label="Search all tools"
              placeholder="Search all tools..."
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter" && searching && available.length)
                  go(available[0].id)
              }}
            />
            {query ? (
              <button title="Clear search" onClick={() => setQuery("")}>
                <X />
              </button>
            ) : (
              <kbd>{navigator.platform.includes("Mac") ? "⌘" : "Ctrl"} K</kbd>
            )}
          </div>
          <div className="offline push">
            <ShieldCheck />
            100% offline
          </div>
          <button
            title={"Theme: " + settings.theme}
            onClick={() =>
              change({
                ...settings,
                theme: themes[(themes.indexOf(settings.theme) + 1) % 3],
              })
            }
          >
            <ThemeIcon />
          </button>
        </header>
        <main ref={main}>
          <div className="content" key={searching ? "search" : page}>
            <div className="row heading">
              {!searching && tool && (
                <button
                  title="Back to dashboard"
                  onClick={() => go("Dashboard")}
                >
                  <ArrowLeft />
                </button>
              )}
              <h1>{title}</h1>
            </div>
            {(settingsError || historyError) && (
              <p role="alert">
                Local storage unavailable. Changes may be lost.
              </p>
            )}
            {error && (
              <div className="row warning" role="alert">
                {error}
                <button
                  className="push"
                  title="Dismiss"
                  onClick={() => setError("")}
                >
                  <X />
                </button>
              </div>
            )}
            {!searching &&
              (isHome || tool || (isCategory && available.length > 0)) &&
              (files.length ? (
                <FilesPanel
                  files={files}
                  pick={pick}
                  toggle={(path) =>
                    setFiles(
                      files.map((f) =>
                        path
                          ? f.path === path
                            ? { ...f, selected: !f.selected }
                            : f
                          : {
                              ...f,
                              selected: selected.length !== files.length,
                            },
                      ),
                    )
                  }
                  remove={(path) =>
                    setFiles(path ? files.filter((f) => f.path !== path) : [])
                  }
                />
              ) : (
                <DropZone pick={pick} compact={!!tool} />
              ))}
            {searching || isHome || isCategory ? (
              <>
                {available.length > 0 && (
                  <>
                    <h2>
                      {files.length ? "Choose a tool" : "Available tools"}
                    </h2>
                    <div className="cards">
                      {available.map((t) => (
                        <button
                          key={t.id}
                          className="card"
                          onClick={() => go(t.id)}
                        >
                          <div className={"tile " + t.color}>
                            <t.icon />
                          </div>
                          <ArrowUpRight className="arrow" />
                          <h3>{t.title}</h3>
                          <p>{t.description}</p>
                        </button>
                      ))}
                    </div>
                  </>
                )}
                {later.length > 0 && (
                  <>
                    <h2>Coming soon</h2>
                    <div className="cards">
                      {later.map((t) => (
                        <div key={t.title} className="soon">
                          <div className={"tile " + t.color}>
                            <t.icon />
                          </div>
                          <strong>{t.title}</strong>
                          <Clock3 className="push" />
                        </div>
                      ))}
                    </div>
                  </>
                )}
                {!available.length && !later.length && (
                  <p className="empty">
                    No matching tools. Try a different name or category.
                  </p>
                )}
              </>
            ) : tool ? (
              <Controls
                {...destination}
                settings={settings}
                tool={tool.id}
                ready={selected.length > 0 && selected.length <= 100}
                run={run}
              />
            ) : page === "Settings" ? (
              <Preferences
                settings={settings}
                change={change}
                {...destination}
              />
            ) : (
              <Jobs
                history={historyPage}
                jobs={historyPage ? history : jobs}
                clear={() =>
                  historyPage
                    ? setHistory([])
                    : setJobs((old) => old.filter(active))
                }
                cancel={(id) => invoke("cancel", { id }).catch(fail)}
                retry={(job) =>
                  submit([job.source], {
                    ...job.options,
                    directory: job.options.directory ? directory : null,
                    overwrite: false,
                  })
                }
              />
            )}
            {selected.length > 100 && tool && <p>Select at most 100 files.</p>}
          </div>
        </main>
      </div>
      {drag && <div className="drag">Drop files here</div>}
      {[browse, folder].map((ref, i) => (
        <input
          key={i}
          type="file"
          multiple
          hidden
          ref={ref}
          onChange={(e) => {
            receive(browserFiles(Array.from(e.target.files ?? [])))
            e.target.value = ""
          }}
        />
      ))}
    </div>
  )
}
