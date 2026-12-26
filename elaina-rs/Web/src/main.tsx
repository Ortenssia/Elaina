import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
import "./index.css";

const TEXT_INPUT_TYPES = new Set([
  "",
  "text",
  "search",
  "url",
  "tel",
  "email",
  "password",
  "number",
]);

// Global context menu protection: prevent Chromium's default context menu
// (Back / Forward / Reload / Inspect) from appearing across the application,
// while preserving Shift+Right-Click for debugging and text editing controls
// (which Theater replaces with its themed menu). Non-text inputs (checkbox,
// range, radio, color, file) must never leak Chromium's default web menu.
window.addEventListener("contextmenu", (event) => {
  if (event.shiftKey) return;
  const target = event.target as HTMLElement | null;
  if (target) {
    if (target.tagName === "TEXTAREA" || target.isContentEditable) return;
    if (
      target instanceof HTMLInputElement &&
      TEXT_INPUT_TYPES.has(target.type.toLowerCase())
    ) {
      return;
    }
  }
  event.preventDefault();
});

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <App />
  </React.StrictMode>,
);

