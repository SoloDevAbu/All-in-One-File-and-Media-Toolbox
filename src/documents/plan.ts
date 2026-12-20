export const defaults = {
  format: "txt",
  sheets: [0],
  delimiter: ",",
  encoding: "utf-8",
  headers: true,
  skip: 0,
  ranges: "",
  dpi: 144,
}
export type Edit = typeof defaults
export type Preview = {
  rows: string[][]
  sheets: string[]
  pages: number | null
  words: number
  characters: number
  paragraphs: number
  images: number
  tables: number
  more: boolean
  scanned: boolean
  truncated: boolean
}
export type Result = { office: boolean; formats: string[]; preview: Preview }
const writing = "doc docx odt rtf txt md markdown html htm pdf"
const slides = "ppt pptx odp"
export const inputs: Record<string, string> = {
  documentConvert: writing,
  spreadsheet: "csv tsv xls xlsx ods json",
  presentation: slides,
  extractText: writing + " " + slides,
}
export const kind = (name: string) => name.split(".").pop()?.toLowerCase() ?? ""
export function options(id: string, { formats, preview }: Result) {
  const list = formats.filter(
    (f) =>
      (f !== "tables" || preview.tables > 0) &&
      (f !== "images" || preview.images > 0),
  )
  if (id === "extractText")
    return list.filter((f) =>
      ["txt", "md", "json", "images", "tables"].includes(f),
    )
  if (id === "spreadsheet")
    return list.sort((a, b) => Number(a === "pdf") - Number(b === "pdf"))
  return list
}
export function label(f: string) {
  return (
    (
      {
        docx: "Editable Word · DOCX",
        md: "Markdown · MD",
        images: "Embedded images",
        tables: "Table rows · CSV",
        txt: "Plain text · TXT",
        png: "Slide images · PNG",
        jpg: "Slide images · JPG",
      } as Record<string, string>
    )[f] || f.toUpperCase()
  )
}
export function choose(selected: number[], index: number, count: number) {
  const current = selected.length
    ? selected
    : Array.from({ length: count }, (_, i) => i)
  if (current.includes(index))
    return current.length > 1 ? current.filter((n) => n !== index) : current
  return [...current, index].sort((a, b) => a - b)
}
