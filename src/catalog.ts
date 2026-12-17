import {
  Image,
  Film,
  Music2,
  FileText,
  Files,
  Archive,
  Wrench,
  Tags,
  ScanText,
  Clapperboard,
  ImagePlus,
  Fingerprint,
  FileSearch,
  Shrink,
  Crop,
  Scaling,
  Scissors,
  FileStack,
  FileArchive,
  Eraser,
  FileType,
  AudioLines,
  WandSparkles,
} from "lucide-react"

export const categories = [
  { name: "Image Tools", icon: Image },
  { name: "Video Tools", icon: Film },
  { name: "Audio Tools", icon: Music2 },
  { name: "PDF Tools", icon: FileText },
  { name: "Document Tools", icon: Files },
  { name: "Archive Tools", icon: Archive },
  { name: "File Utilities", icon: Wrench },
  { name: "Metadata Tools", icon: Tags },
  { name: "OCR & AI Tools", icon: ScanText },
  { name: "GIF Tools", icon: Clapperboard },
]

export const tools = [
  {
    id: "convert",
    title: "Image Converter",
    description: "Convert JPG, PNG, WebP, AVIF, BMP, TIFF, ICO and SVG.",
    icon: ImagePlus,
    color: "purple",
    category: 0,
  },
  {
    id: "info",
    title: "File Information",
    description: "Inspect file details and metadata.",
    icon: FileSearch,
    color: "blue",
    category: 6,
  },
  {
    id: "checksum",
    title: "Checksum Generator",
    description: "Generate MD5, SHA-1 and SHA-256 hashes.",
    icon: Fingerprint,
    color: "green",
    category: 6,
  },
  {
    id: "compress",
    title: "Image Compressor",
    description: "Reduce file size with quality or target size controls.",
    icon: Shrink,
    color: "orange",
    category: 0,
  },
  {
    id: "resize",
    title: "Image Resizer",
    description: "Resize by pixels, percentage or a preset.",
    icon: Scaling,
    color: "blue",
    category: 0,
  },
  {
    id: "crop",
    title: "Crop & Transform",
    description: "Crop, rotate, straighten and flip images.",
    icon: Crop,
    color: "pink",
    category: 0,
  },
] as const
export type Tool = (typeof tools)[number]["id"]
export const upcoming = [
  { title: "Video Trimmer", category: 1, icon: Scissors, color: "orange" },
  { title: "Audio Converter", category: 2, icon: AudioLines, color: "pink" },
  { title: "Merge PDFs", category: 3, icon: FileStack, color: "orange" },
  { title: "Document Converter", category: 4, icon: FileType, color: "blue" },
  {
    title: "Archive Extractor",
    category: 5,
    icon: FileArchive,
    color: "green",
  },
  { title: "Metadata Remover", category: 7, icon: Eraser, color: "blue" },
  { title: "Text Recognition", category: 8, icon: ScanText, color: "purple" },
  { title: "GIF Maker", category: 9, icon: WandSparkles, color: "pink" },
]
export const matches = (
  query: string,
  item: { title: string; description?: string; category: number },
) =>
  [item.title, item.description, categories[item.category].name]
    .join(" ")
    .toLowerCase()
    .includes(query.trim().toLowerCase())
