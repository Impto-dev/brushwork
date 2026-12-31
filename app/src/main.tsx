import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { App } from "./App";
import { Guard } from "./HelpPanels";
import { broke } from "./log";
import "./styles.css";

window.addEventListener("error", (e) => broke(e.error ?? e.message));
window.addEventListener("unhandledrejection", (e) => broke(e.reason));

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <Guard>
      <App />
    </Guard>
  </StrictMode>,
);
