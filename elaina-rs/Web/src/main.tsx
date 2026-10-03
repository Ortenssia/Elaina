import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
import "./index.css";

// Global context menu protection: prevent Chromium's default context menu
// (Back / Forward / Reload / Inspect) from appearing across the application,
// while preserving native text editing context menu in inputs and textareas.
window.addEventListener("contextmenu", (event) => {
  const target = event.target as HTMLElement | null;
  if (
    target &&
    (target.tagName === "INPUT" ||
      target.tagName === "TEXTAREA" ||
      target.isContentEditable)
  ) {
    return;
  }
  event.preventDefault();
});

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <App />
  </React.StrictMode>,
);

