import {
  lazy,
  Suspense,
  useMemo,
  useLayoutEffect,
  useCallback,
  useSyncExternalStore,
  useEffect,
  useRef,
  useState,
} from "react"
import { invoke } from "@tauri-apps/api/core"
import { listen } from "@tauri-apps/api/event"
import {
  PanelsTopLeft,
  ArrowLeft,
  LayoutGrid,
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
  browserFiles,
  defaults,
  desktop,
  themes,
  useLocal,
  validSettings,
  type Selection,
  type Options,
  type Info,
} from "./model"
import { ToolCatalog } from "./ToolCatalog"
import { Preferences, DropZone } from "./Workspace"
import { drainJobs, subscribe, jobCount, jobError, clearJobs } from "./jobs"
import { clearPreviews, releasePreview } from "./previews"
import { watchIdle } from "./memory"

const SoftwareUpdates = lazy(() => import("./desktop/Updates"))
const Licenses = lazy(() => import("./desktop/Licenses"))
const loadDesk = () => import("./desktop/controller")
const loadSettings = () => import("./desktop/Preferences")
const DesktopPreferences = lazy(loadSettings)
const loadBatch = () => import("./batch/Studio")
const Batch = lazy(loadBatch)
const loadFiles = () => import("./FilesPanel")
const loadVision = () => import("./vision/Studio")
const Vision = lazy(loadVision)
const loadMetadata = () => import("./filetools/Metadata")
const Metadata = lazy(loadMetadata)
const loadRename = () => import("./filetools/Rename")
const Rename = lazy(loadRename)
const loadArchive = () => import("./filetools/Archive")
const ArchiveStudio = lazy(loadArchive)
const loadDocuments = () => import("./documents/Studio")
const DocumentStudio = lazy(loadDocuments)
const loadPDF = () => import("./pdf/Studio")
const PDFStudio = lazy(loadPDF)
const loadMedia = () => import("./media/Studio")
const Studio = lazy(loadMedia)
const loadJobs = () => import("./JobList")
const loadEditor = () => import("./images/Editor")
const loadControls = () => import("./Controls")
// Browser previews can lose their local HTTP connection after initial load.
if (!desktop) {
  void Promise.all([
    loadFiles(),
    loadSettings(),
    loadBatch(),
    loadMetadata(),
    loadVision(),
    loadRename(),
    loadArchive(),
    loadPDF(),
    loadDocuments(),
    loadMedia(),
    loadJobs(),
    loadEditor(),
    loadControls(),
  ]).then(() => {
    document.documentElement.dataset.offlineReady = "true"
  })
}
const Editor = lazy(loadEditor)
const Jobs = lazy(loadJobs)
const Controls = lazy(loadControls)
function QueueBadge() {
  const count = useSyncExternalStore(subscribe, jobCount)
  return count > 0 ? <b>{count}</b> : null
}

type Page =
  | "Dashboard"
  | "Processing History"
  | "Settings"
  | "Processing Queue"
  | Tool
  | number
const categoryCounts = categories.map(
  (_, index) => tools.filter((t) => t.category === index).length,
)
type Origin = {
  page: number | "Dashboard"
  query: string
  top: number
  tool: Tool
}
function Loading() {
  return (
    <p className="loading" role="status">
      Opening workspace…
    </p>
  )
}

type Input = Info & { selected: boolean }
export function mergeFiles(current: Input[], incoming: Info[]) {
  const map = new Map(current.map((f) => [f.path, f]))
  for (const file of incoming) map.set(file.path, { ...file, selected: true })
  return [...map.values()].slice(0, 16384)
}

export default function App() {
  const [upgrade, announce] = useState("")
  useEffect(() => {
    if (!desktop) return
    const show = (e: Event) => announce((e as CustomEvent<string>).detail)
    window.addEventListener("update-offer", show)
    let timer: number | undefined
    if (localStorage.getItem("updates.auto") === "yes") {
      timer = window.setTimeout(
        () => void import("./desktop/Updates").then((m) => m.check(true)),
        15000,
      )
    }
    return () => {
      clearTimeout(timer)
      window.removeEventListener("update-offer", show)
    }
  }, [])
  useEffect(() => {
    if (desktop && navigator.userAgent.includes("Windows")) {
      return watchIdle((idle) => {
        void invoke("memory_hint", { idle }).catch(() => {})
      })
    }
  }, [])
  const [recipe, setRecipe] = useState<import("./batch/Studio").Draft>()
  const [page, setPage] = useState<Page>("Dashboard")
  const [query, setQuery] = useState("")
  const [favoritesOnly, setFavoritesOnly] = useState(false)
  const [origin, setOrigin] = useState<Origin>()
  const restore = useRef<Origin | undefined>(undefined)
  const beforeSearch = useRef<
    { top: number; control?: HTMLElement } | undefined
  >(undefined)
  const [filter, setFilter] = useState("")
  const [collapsed, setCollapsed] = useState(() => window.innerWidth < 900)
  const [drag, setDrag] = useState(false)
  const [files, setFiles] = useState<Input[]>([])
  const historyError = useSyncExternalStore(subscribe, jobError)
  const [discovering, setDiscovering] = useState(false)
  const generation = useRef(0)
  const releases = useRef(new Set<Promise<void>>())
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
  const selected = useMemo(() => files.filter((f) => f.selected), [files])
  const tool = tools.find((t) => t.id === page)
  const isHome = page === "Dashboard"
  const isCategory = typeof page === "number"
  const searching = !!query.trim()
  const ThemeIcon = { Light: Sun, Dark: Moon, System: Monitor }[settings.theme]
  const available = useMemo(() => {
    if (!searching)
      return isCategory ? tools.filter((t) => t.category === page) : tools
    const phrase = query.trim().toLowerCase()
    const rank = (t: (typeof tools)[number]) =>
      Number(t.title.toLowerCase().includes(phrase))
    return tools
      .filter((t) => matches(phrase, t))
      .sort((a, b) => rank(b) - rank(a))
  }, [query, page, searching, isCategory])
  const later = useMemo(
    () =>
      searching
        ? upcoming.filter((t) => matches(query, t))
        : isCategory
          ? upcoming.filter((t) => t.category === page)
          : upcoming,
    [query, page, searching, isCategory],
  )
  const go = useCallback((next: Page) => {
    beforeSearch.current = undefined
    setOrigin(undefined)
    setError("")
    setPage(next)
    setQuery("")
    main.current?.scrollTo?.(0, 0)
  }, [])
  const open = useCallback(
    (id: Tool) => {
      const previous: Origin = {
        page: typeof page === "number" ? page : "Dashboard",
        query,
        top: main.current?.scrollTop ?? 0,
        tool: id,
      }
      go(id)
      setOrigin(previous)
    },
    [go, page, query],
  )

  function back() {
    if (!origin) return go("Dashboard")
    restore.current = origin
    go(origin.page)
    setQuery(origin.query)
  }

  // Restore the opener after the keyed catalog is mounted. The grid can reflow
  // when a window is resized or files are added while using a tool.
  const previousPage = useRef(page)
  useLayoutEffect(() => {
    const root = main.current
    if (!root) return
    const last = restore.current
    if (last) {
      restore.current = undefined
      root.scrollTop = last.top
      const card = root.querySelector<HTMLButtonElement>(
        '[data-tool="' + last.tool + '"]',
      )
      card?.focus({ preventScroll: true })
      card?.scrollIntoView?.({ block: "nearest" })
    } else if (
      !searching &&
      (previousPage.current !== page || (origin && !beforeSearch.current))
    ) {
      root.scrollTop = 0
      root.querySelector<HTMLElement>("h1")?.focus({ preventScroll: true })
    } else if (!searching && beforeSearch.current) {
      const { top, control } = beforeSearch.current
      beforeSearch.current = undefined
      root.scrollTop = top
      if (control?.isConnected) control.focus({ preventScroll: true })
    }
    previousPage.current = page
  }, [page, searching, origin])

  // React.lazy can still suspend the first render after a successful import.
  // Install the resolved component as soon as the picker or discovery starts.
  const [FilesPanel, setFilesPanel] =
    useState<typeof import("./FilesPanel").default>()
  const requestedList = useRef(false)
  function prepareList() {
    if (requestedList.current) return
    requestedList.current = true
    void loadFiles()
      .then((module) => setFilesPanel(() => module.default))
      .catch((reason) => {
        requestedList.current = false
        fail(reason)
      })
  }
  function receive({ files: incoming, errors }: Selection) {
    if (incoming.length) {
      prepareList()
      setFiles((old) => mergeFiles(old, incoming))
      setQuery("")
      setPage((p) =>
        typeof p === "number" || tools.some((t) => t.id === p)
          ? p
          : "Dashboard",
      )
    }
    setError(errors.join(" · "))
    setDrag(false)
  }
  const fail = (e: unknown) => setError(String(e))
  const desk = useRef<
    Promise<typeof import("./desktop/controller")> | undefined
  >(undefined)
  const theme = useRef(settings.theme)
  useEffect(() => {
    theme.current = settings.theme
    void desk.current?.then((m) => m.changeTheme(settings.theme))
  }, [settings.theme])
  const connect = () =>
    (desk.current ??= loadDesk().then(async (m) => {
      await m.start(
        (page) => {
          if (["batch", "rename", "archiveExtract"].includes(page))
            setFiles((old) => old.map((f) => ({ ...f, selected: false })))
          go(page)
        },
        fail,
        theme.current,
      )
      return m
    }))
  useEffect(() => {
    if (!desktop) return
    let live = true
    const listener = listen<import("./desktop/controller").Message>(
      "desktop",
      ({ payload }) => {
        if (live)
          void connect()
            .then((m) => m.dispatch(payload))
            .catch(fail)
      },
    )
    void listener.then(() => {
      const stored = localStorage.getItem("desktop.v1")
      if (!live || !stored) return
      try {
        const p = JSON.parse(stored)
        if (
          p.enabled ||
          p.background ||
          p.minimize ||
          p.tray ||
          p.notify ||
          p.startup ||
          p.keys?.some(Boolean)
        )
          void connect().catch(fail)
      } catch {
        fail(
          "Desktop preferences could not be read. Restore defaults in Settings.",
        )
      }
    })
    return () => {
      live = false
      void listener.then((stop) => stop())
    }
  }, [])
  useEffect(() => {
    if (desktop && page === "Settings") void connect().catch(fail)
  }, [page])

  useEffect(() => {
    if (folder.current) folder.current.setAttribute("webkitdirectory", "")
    const shortcut = (e: KeyboardEvent) => {
      if (e.isComposing) return
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "k") {
        e.preventDefault()
        if (main.current?.contains(document.activeElement))
          beforeSearch.current = {
            top: main.current.scrollTop,
            control: document.activeElement as HTMLElement,
          }
        search.current?.focus()
        search.current?.select()
      }
      if (
        (e.ctrlKey || e.metaKey) &&
        e.shiftKey &&
        ["b", "q"].includes(e.key.toLowerCase())
      ) {
        e.preventDefault()
        go(e.key.toLowerCase() === "q" ? "Processing Queue" : "batch")
      }
      if (e.key === "Escape") {
        if (!search.current?.value.trim() && beforeSearch.current?.control) {
          beforeSearch.current.control.focus()
          beforeSearch.current = undefined
        }
        setQuery("")
        if (!beforeSearch.current?.control && search.current?.value)
          search.current.focus()
      }
    }
    window.addEventListener("keydown", shortcut)
    const listeners = desktop
      ? [
          listen("busy", () => {
            go("Processing Queue")
            setError("Wait for running jobs or cancel them before closing.")
          }),
          listen<boolean>("dragging", (e) => setDrag(e.payload)),
          listen<string | null>("selection", ({ payload }) => {
            if (payload) fail(payload)
            else void discover()
          }),
          listen("jobs-ready", () => void drainJobs().catch(fail)),
        ]
      : []
    return () => {
      window.removeEventListener("keydown", shortcut)
      for (const listener of listeners) void listener.then((stop) => stop())
    }
  }, [])
  useEffect(() => {
    if (!desktop) return
    let current = true
    invoke<string | null>("configure", { limit: settings.limit })
      .then((path) => {
        if (current) setDirectory(path)
      })
      .catch(fail)
    return () => {
      current = false
    }
  }, [settings.limit])
  async function discover() {
    prepareList()
    const current = ++generation.current
    setDiscovering(true)
    setError("")
    let first = true
    const errors: string[] = []
    try {
      while (current === generation.current) {
        const page = await invoke<Selection & { more: boolean }>("read_inputs")
        if (current !== generation.current) break
        if (page.files.length) {
          if (first) receive({ files: page.files, errors: [] })
          else setFiles((old) => mergeFiles(old, page.files))
          first = false
        }
        for (const error of page.errors)
          if (errors.length < 5) errors.push(error)
        if (!page.more) break
        await new Promise((resolve) => setTimeout(resolve, 0))
      }
      if (current === generation.current) setError(errors.join(" · "))
    } catch (e) {
      fail(e)
    } finally {
      if (current === generation.current) setDiscovering(false)
    }
  }
  function remove(path?: string) {
    if (!path) {
      generation.current++
      setDiscovering(false)
      clearPreviews()
    } else releasePreview(path)
    setFiles((old) => (path ? old.filter((f) => f.path !== path) : []))
    if (desktop) {
      const pending = releases.current
      const release = invoke<void>("release_inputs", {
        path: path ?? null,
      }).catch(fail)
      pending.add(release)
      void release.then(() => pending.delete(release))
    }
  }
  async function pick(isFolder: boolean, recursive = false) {
    if (!desktop) return (isFolder ? folder : browse).current?.click()
    prepareList()
    try {
      // Native cleanup runs on a worker and can reset discovery. Let the UI
      // clear immediately, but never register a new picker result ahead of it.
      if (releases.current.size) await Promise.all(releases.current)
      if (
        await invoke<boolean>("choose_inputs", { folder: isFolder, recursive })
      )
        await discover()
    } catch (e) {
      fail(e)
    }
  }
  const destination = {
    directory,
    choose: (reset: boolean) =>
      invoke<string | null>("choose_output", { reset })
        .then(setDirectory)
        .catch(fail),
  }
  async function submit(
    paths: string[],
    options: Options,
    retryId: number | null = null,
  ) {
    try {
      let batch: number | undefined
      if (!["checksum", "info"].includes(options.operation.tool)) {
        const { fromTool, remember } = await import("./batch/store")
        const plan = fromTool(options)
        if (plan) {
          batch =
            Date.now() * 1000 +
            (crypto.getRandomValues(new Uint16Array(1))[0] % 1000)
          remember(batch, plan)
        }
      }
      await invoke("submit", { paths, options, retryId, batch })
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
        : { tool: "info" }
    void submit(
      selected.map((f) => f.path),
      {
        operation,
        report,
        directory: report ? directory : null,
        suffix: settings.suffix,
        overwrite: settings.overwrite && selected.length === 1 && report,
      },
    )
  }
  function nav(p: Page, label: string, Icon: typeof Search) {
    return (
      <button
        key={p}
        title={label}
        aria-label={label}
        aria-current={
          searching
            ? undefined
            : page === p
              ? "page"
              : tool?.category === p
                ? "location"
                : undefined
        }
        onClick={() => {
          if (p === "Dashboard") setFavoritesOnly(false)
          go(p)
        }}
      >
        <Icon />
        <span>{label}</span>
        {typeof p === "number" && (
          <span className="categoryCount" aria-hidden>
            {categoryCounts[p]}
          </span>
        )}
        {p === "Processing Queue" && <QueueBadge />}
      </button>
    )
  }
  const title = isCategory ? categories[page].name : (tool?.title ?? page)
  const toggle = (path?: string) =>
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

  const toolCards = (searching || isHome || isCategory) && (
    <ToolCatalog
      items={available}
      open={open}
      searching={searching}
      heading={
        searching
          ? "Search results"
          : files.length
            ? "Choose a tool"
            : "Available tools"
      }
      favoritesOnly={!searching && isHome && favoritesOnly}
      filter={!searching && isHome ? setFavoritesOnly : undefined}
    />
  )

  const editing = tool && (tool.category !== 6 || tool.id === "rename")
  const historyPage = page === "Processing History"
  useEffect(() => {
    if (searching) {
      document
        .querySelectorAll("main audio, main video")
        .forEach((el) => (el as HTMLMediaElement).pause())
    }
  }, [searching])
  return (
    <div
      className={
        "app theme-" + settings.theme + (collapsed ? " collapsed" : "")
      }
      onDragOver={(e) => {
        e.preventDefault()
        if (e.dataTransfer.types.includes("Files")) setDrag(true)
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
          <span className="brandMark" aria-hidden />
          <span>Toolbox</span>
        </div>
        <nav aria-label="Tools">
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
                onKeyDown={(e) => {
                  if (e.key === "Escape") setFilter("")
                }}
              />
              {filter && (
                <button title="Clear filter" onClick={() => setFilter("")}>
                  <X />
                </button>
              )}
            </div>
          )}
          {!collapsed &&
            filter &&
            !categories.some((c) =>
              c.name.toLowerCase().includes(filter.trim().toLowerCase()),
            ) && (
              <p className="noCategories" role="status">
                No matching categories
              </p>
            )}
          {categories.map(({ name, icon }, i) =>
            collapsed ||
            name.toLowerCase().includes(filter.trim().toLowerCase())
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
            aria-expanded={!collapsed}
            title={collapsed ? "Expand sidebar" : "Collapse sidebar"}
            onClick={() => setCollapsed(!collapsed)}
          >
            <PanelLeft />
          </button>
          <div className="search">
            <Search />
            <input
              onBlur={() => {
                if (!searching) beforeSearch.current = undefined
              }}
              aria-keyshortcuts="Control+k Meta+k"
              ref={search}
              aria-label="Search all tools"
              placeholder="Search all tools…"
              value={query}
              onChange={(e) => {
                if (
                  !searching &&
                  e.target.value.trim() &&
                  !beforeSearch.current
                )
                  beforeSearch.current = { top: main.current?.scrollTop ?? 0 }
                setQuery(e.target.value)
                if (e.target.value.trim()) main.current?.scrollTo?.(0, 0)
              }}
              onKeyDown={(e) => {
                if (
                  e.nativeEvent.isComposing ||
                  !searching ||
                  !available.length
                )
                  return
                if (e.key === "Enter" && !e.ctrlKey && !e.metaKey)
                  open(available[0].id)
                if (e.key === "ArrowDown") {
                  e.preventDefault()
                  main.current
                    ?.querySelector<HTMLButtonElement>(".card")
                    ?.focus()
                }
              }}
            />
            {query ? (
              <button
                title="Clear search"
                onClick={() => {
                  setQuery("")
                  search.current?.focus()
                }}
              >
                <X />
              </button>
            ) : (
              <kbd>{navigator.platform.includes("Mac") ? "⌘" : "Ctrl"} K</kbd>
            )}
          </div>
          <div className="offline push">
            <ShieldCheck />
            Offline processing
          </div>
          {desktop && (
            <button
              title="Toggle Drop Zone"
              aria-label="Toggle Drop Zone"
              onClick={() =>
                void connect()
                  .then((m) => m.dispatch({ key: "toggle" }))
                  .catch(fail)
              }
            >
              <PanelsTopLeft />
            </button>
          )}
          {upgrade && (
            <button
              className="link"
              onClick={() => {
                go("Settings")
                requestAnimationFrame(() =>
                  document.getElementById("software-updates")?.scrollIntoView(),
                )
              }}
            >
              Update {upgrade}
            </button>
          )}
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
          {searching && (
            <section className="content searchResults" aria-label="Tool search">
              {available.length ? (
                toolCards
              ) : (
                <>
                  <h1>Search results</h1>
                  <div className="empty" role="status">
                    <Search aria-hidden />
                    <h2>No matching tools</h2>
                    <p>Try a format like PDF or an action like compress.</p>
                    <button
                      className="secondary"
                      onClick={() => {
                        setQuery("")
                        search.current?.focus()
                      }}
                    >
                      Clear search
                    </button>
                  </div>
                </>
              )}
            </section>
          )}
          <div
            className={
              editing
                ? "content editing"
                : page === "Settings"
                  ? "content preferences"
                  : "content"
            }
            key={page}
            hidden={searching}
          >
            <div className="row heading">
              {!searching && tool && (
                <button
                  title={
                    origin?.query
                      ? "Back to search results"
                      : typeof origin?.page === "number"
                        ? "Back to " + categories[origin.page].name
                        : "Back to dashboard"
                  }
                  onClick={back}
                >
                  <ArrowLeft />
                </button>
              )}
              {tool && (
                <span className={"tile " + tool.color}>
                  <tool.icon />
                </span>
              )}
              <h1 tabIndex={-1}>{title}</h1>
            </div>
            {(settingsError || historyError) && (
              <p role="alert">
                Local storage unavailable. Changes may be lost.
              </p>
            )}
            {discovering && (
              <small aria-busy="true" role="status">
                Reading files…
              </small>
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
              !editing &&
              (isHome || tool || (isCategory && available.length > 0)) &&
              (files.length ? (
                FilesPanel ? (
                  <FilesPanel
                    files={files}
                    selectedCount={selected.length}
                    pick={pick}
                    toggle={toggle}
                    remove={remove}
                  />
                ) : (
                  <small role="status">Opening file list…</small>
                )
              ) : (
                <DropZone pick={pick} compact={!!tool} />
              ))}
            {isHome || isCategory ? (
              !searching && (
                <>
                  {available.length > 0 && toolCards}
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
              )
            ) : tool?.category === 10 || historyPage ? (
              <Suspense fallback={<Loading />}>
                <Batch
                  page={
                    historyPage
                      ? "history"
                      : (tool?.id as "batch" | "workflow" | "presets")
                  }
                  draft={recipe}
                  edit={setRecipe}
                  files={files}
                  pick={pick}
                  toggle={toggle}
                  bulk={(paths, value) =>
                    setFiles((prev) =>
                      prev.map((f) =>
                        paths.has(f.path) ? { ...f, selected: value } : f,
                      ),
                    )
                  }
                  remove={remove}
                  busy={discovering}
                  {...destination}
                  go={go}
                  fail={fail}
                />
              </Suspense>
            ) : tool?.category === 8 ? (
              <Suspense fallback={<Loading />}>
                <Vision
                  key={tool.id}
                  ocr={tool.id === "ocr"}
                  files={files}
                  pick={pick}
                  toggle={toggle}
                  remove={remove}
                  busy={discovering}
                  {...destination}
                  submit={(paths, edit) =>
                    void submit(paths, {
                      operation: { tool: "vision", edit },
                      directory,
                      report: false,
                      overwrite: false,
                      suffix: settings.suffix,
                    })
                  }
                />
              </Suspense>
            ) : tool?.category === 7 ? (
              <Suspense fallback={<Loading />}>
                <Metadata
                  key={tool.id}
                  clean={tool.id === "metaclean"}
                  files={files}
                  pick={pick}
                  toggle={toggle}
                  remove={remove}
                  busy={discovering}
                  {...destination}
                  submit={(edit) =>
                    void submit(
                      selected.map((f) => f.path),
                      {
                        operation: { tool: "metadata", edit },
                        directory,
                        report: false,
                        overwrite: false,
                        suffix: settings.suffix,
                      },
                    )
                  }
                />
              </Suspense>
            ) : tool?.id === "rename" ? (
              <Suspense fallback={<Loading />}>
                <Rename
                  files={files}
                  pick={pick}
                  toggle={toggle}
                  remove={remove}
                  busy={discovering}
                  queued={() => {
                    remove()
                    go("Processing Queue")
                  }}
                />
              </Suspense>
            ) : tool?.category === 5 ? (
              <Suspense fallback={<Loading />}>
                <ArchiveStudio
                  key={tool.id}
                  extract={tool.id === "archiveExtract"}
                  files={files}
                  pick={pick}
                  toggle={toggle}
                  remove={remove}
                  busy={discovering}
                  {...destination}
                  submit={(edit) =>
                    void submit(
                      selected.map((f) => f.path),
                      {
                        operation: { tool: "archive", edit },
                        directory,
                        report: false,
                        overwrite: false,
                        suffix: settings.suffix,
                      },
                    )
                  }
                />
              </Suspense>
            ) : tool?.category === 0 ? (
              <Suspense fallback={<Loading />}>
                <Editor
                  tool={tool.id}
                  files={files}
                  selected={selected.length}
                  busy={discovering}
                  pick={pick}
                  toggle={toggle}
                  remove={remove}
                  settings={settings}
                  {...destination}
                  submit={(edit) =>
                    void submit(
                      selected.map((f) => f.path),
                      {
                        operation: { tool: "image", edit },
                        directory,
                        report: false,
                        overwrite: settings.overwrite && selected.length === 1,
                        suffix: settings.suffix,
                      },
                    )
                  }
                />
              </Suspense>
            ) : tool?.category === 3 ? (
              <Suspense fallback={<Loading />}>
                <PDFStudio
                  openOCR={() => go("ocr")}
                  key={tool.id}
                  id={tool.id}
                  files={files}
                  busy={discovering}
                  pick={pick}
                  toggle={toggle}
                  remove={remove}
                  {...destination}
                  submit={(paths, edit) =>
                    void submit(paths, {
                      operation: { tool: "pdf", edit },
                      directory,
                      report: false,
                      overwrite: false,
                      suffix: settings.suffix,
                    })
                  }
                />
              </Suspense>
            ) : tool?.category === 4 ? (
              <Suspense fallback={<Loading />}>
                <DocumentStudio
                  openOCR={() => go("ocr")}
                  key={tool.id}
                  id={tool.id}
                  files={files}
                  busy={discovering}
                  pick={pick}
                  toggle={toggle}
                  remove={remove}
                  {...destination}
                  submit={(paths, edit) =>
                    void submit(paths, {
                      operation: { tool: "document", edit },
                      directory,
                      report: false,
                      overwrite: false,
                      suffix: settings.suffix,
                    })
                  }
                />
              </Suspense>
            ) : tool && tool.category !== 6 ? (
              <Suspense fallback={<Loading />}>
                <Studio
                  key={tool.id}
                  id={tool.id}
                  files={files}
                  busy={discovering}
                  pick={pick}
                  toggle={toggle}
                  remove={remove}
                  {...destination}
                  submit={(paths, edit) =>
                    void submit(paths, {
                      operation: { tool: "media", edit },
                      directory,
                      report: false,
                      overwrite: false,
                      suffix: settings.suffix,
                    })
                  }
                />
              </Suspense>
            ) : tool ? (
              <Suspense fallback={<Loading />}>
                <Controls
                  {...destination}
                  settings={settings}
                  tool={tool.id}
                  ready={
                    !discovering &&
                    selected.length > 0 &&
                    selected.length <= 16384
                  }
                  run={run}
                />
              </Suspense>
            ) : page === "Settings" ? (
              <>
                <Preferences
                  settings={settings}
                  change={change}
                  {...destination}
                />
                <Suspense fallback={<Loading />}>
                  <DesktopPreferences />
                  {desktop && <SoftwareUpdates />}
                  {desktop && <Licenses />}
                </Suspense>
              </>
            ) : (
              <Suspense fallback={<Loading />}>
                <Jobs
                  browse={() => {
                    setFavoritesOnly(false)
                    go("Dashboard")
                  }}
                  fail={fail}
                  review={(draft) => {
                    setRecipe(draft)
                    go("workflow")
                  }}
                  clear={() => clearJobs(false)}
                  cancel={(id) => invoke("cancel", { id }).catch(fail)}
                  retry={(job) => {
                    const op = job.options.operation
                    if (op.tool === "workflow") return
                    if (op.tool === "archive")
                      return go(
                        op.edit.action === "create"
                          ? "archive"
                          : "archiveExtract",
                      )
                    if (op.tool === "metadata")
                      return go(
                        op.edit.action === "clear" ? "metaclean" : "metadata",
                      )
                    if (op.tool === "vision")
                      return go(
                        ["fast", "best"].includes(op.edit.model)
                          ? "ocr"
                          : "cutout",
                      )
                    if (op.tool === "rename") return go("rename")
                    return submit(
                      [job.source],
                      {
                        ...job.options,
                        directory: job.options.directory ? directory : null,
                        overwrite: false,
                      },
                      job.id,
                    )
                  }}
                />
              </Suspense>
            )}
            {selected.length > 16384 && tool && (
              <p>Select at most 16,384 files.</p>
            )}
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
