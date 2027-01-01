import { memo, useCallback } from "react"
import { LayoutGrid, List, Star } from "lucide-react"
import { tools, type Tool } from "./catalog"
import { useLocal } from "./model"

const Card = memo(function Card({
  item,
  open,
  saved,
  filtered,
  toggle,
}: {
  item: (typeof tools)[number]
  open: (tool: Tool) => void
  filtered: boolean
  saved: boolean
  toggle: (tool: Tool) => void
}) {
  return (
    <div className="toolItem">
      <button
        className="card"
        data-tool={item.id}
        onClick={() => open(item.id)}
      >
        <span className={"tile " + item.color}>
          <item.icon />
        </span>
        <h3>{item.title}</h3>
        <p>{item.description}</p>
      </button>
      <button
        className="favorite"
        aria-pressed={saved}
        aria-label={"Favorite " + item.title}
        title={
          (saved ? "Remove from favorites" : "Add to favorites") +
          " · " +
          item.title
        }
        onClick={(e) => {
          // If the toggle removes this card, keep keyboard focus in the catalog.
          if (saved && filtered) {
            const row = e.currentTarget.parentElement
            const next = row?.nextElementSibling ?? row?.previousElementSibling
            const target =
              next?.querySelector<HTMLButtonElement>(".favorite") ??
              row
                ?.closest(".content")
                ?.querySelector<HTMLButtonElement>(".onlyFavorites")
            target?.focus()
          }
          toggle(item.id)
        }}
      >
        <Star />
      </button>
    </div>
  )
})

export const ToolCatalog = memo(function ToolCatalog({
  items,
  open,
  heading,
  searching,
  favoritesOnly,
  filter,
}: {
  items: readonly (typeof tools)[number][]
  open: (tool: Tool) => void
  heading: string
  searching: boolean
  favoritesOnly: boolean
  filter?: (enabled: boolean) => void
}) {
  const [favorites, save, saveError] = useLocal<Tool[]>(
    "favoriteTools.v1",
    [],
    (ids) =>
      Array.isArray(ids) &&
      ids.length <= tools.length &&
      ids.every((id) => tools.some((t) => t.id === id)),
  )
  const [layout, setLayout, layoutError] = useLocal<"grid" | "list">(
    "catalogLayout.v1",
    "grid",
    (v) => v === "grid" || v === "list",
  )
  const toggle = useCallback(
    (id: Tool) => {
      save((prev) =>
        prev.includes(id) ? prev.filter((key) => key !== id) : [...prev, id],
      )
    },
    [save],
  )
  const visible = favoritesOnly
    ? items.filter((item) => favorites.includes(item.id))
    : items
  const Heading = searching ? "h1" : "h2"
  return (
    <>
      <div className="catalogBar">
        <Heading>{heading}</Heading>
        <span role="status" className="toolCount">
          {visible.length}
          <span className="sr-only">
            {visible.length === 1 ? " tool" : " tools"}
          </span>
        </span>
        {filter && (
          <button
            className="onlyFavorites"
            aria-pressed={favoritesOnly}
            onClick={() => filter(!favoritesOnly)}
          >
            <Star /> Favorites
          </button>
        )}
        <div className="segments" role="group" aria-label="Tool layout">
          <button
            title="Grid view"
            aria-pressed={layout === "grid"}
            onClick={() => setLayout("grid")}
          >
            <LayoutGrid />
          </button>
          <button
            title="List view"
            aria-pressed={layout === "list"}
            onClick={() => setLayout("list")}
          >
            <List />
          </button>
        </div>
      </div>
      {(saveError || layoutError) && (
        <p role="alert">Could not save catalog preferences on this device.</p>
      )}
      {visible.length ? (
        <div className={"cards" + (layout === "list" ? " asList" : "")}>
          {visible.map((item) => (
            <Card
              key={item.id}
              item={item}
              filtered={favoritesOnly}
              open={open}
              saved={favorites.includes(item.id)}
              toggle={toggle}
            />
          ))}
        </div>
      ) : (
        <div className="empty">
          <Star />
          <h3>No favorites yet</h3>
          <p>Select the star on a tool to keep it here.</p>
          <button className="secondary" onClick={() => filter?.(false)}>
            Show all tools
          </button>
        </div>
      )}
    </>
  )
})
