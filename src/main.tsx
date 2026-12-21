import { StrictMode } from "react"
import { createRoot } from "react-dom/client"
import App from "./App"
import "@toolbox-font.css"
import "./index.css"

performance.mark("toolbox-render")
createRoot(document.getElementById("root")!).render(<StrictMode><App /></StrictMode>)
