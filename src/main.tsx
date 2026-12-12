import { StrictMode } from "react";
import { createRoot } from "react-dom/client";

// Load shared layers first so page-level CSS (imported by pages below) can
// override component defaults without juggling selector specificity.
import "./styles/tokens.css";
import "./styles/base.css";
import "./styles/components.css";
import "./styles/pages.css";

import App from "./App";

const container = document.getElementById("root");
if (!container) {
  throw new Error("Root container #root is missing from index.html");
}

// Pre-seed window focus state before the first paint to avoid an active flash.
document.documentElement.dataset.focused = "true";

// Browser preview (`pnpm dev`) has no OS acrylic: draw a wallpaper-ish backdrop
// so the translucent window scrim still previews the intended material depth.
if (!(window as Window & { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__) {
  document.documentElement.dataset.preview = "true";
}

createRoot(container).render(
  <StrictMode>
    <App />
  </StrictMode>,
);
