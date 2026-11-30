import { render } from "preact";
import "./index.css";
import "./i18n";
import { App } from "./App";
import { applyTheme, type ThemeSetting } from "./theme";

// The theme kept in the browser (`sowel_theme`: light, dark, else the system's), before the first
// paint; `data-theme` on <html> (spec 078).
applyTheme(localStorage.getItem("sowel_theme") as ThemeSetting | null);

const root = document.getElementById("app");
if (root) render(<App />, root);
