import "@fontsource/paytone-one/400.css";
import "@fontsource/be-vietnam-pro/400.css";
import "@fontsource/be-vietnam-pro/600.css";
import { createRoot } from "react-dom/client";
import { App } from "./App";
import { boot } from "./store";
import "./style.css";

createRoot(document.getElementById("root")!).render(<App />);
boot();
