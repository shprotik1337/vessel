import { createRoot } from "react-dom/client";
import "@fontsource-variable/inter/opsz.css";
import "./site.css";
import { App } from "./App";

createRoot(document.getElementById("root")!).render(<App />);
