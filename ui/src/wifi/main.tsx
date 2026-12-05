import { render } from "preact";
import "./wifi.css";
import { applyTheme } from "../theme";
import { WifiSetupPage } from "./WifiSetupPage";

// The phone's own theme: this origin (the box's hotspot) has no setting kept in the browser.
applyTheme(null);

const root = document.getElementById("app");
if (root) render(<WifiSetupPage />, root);
