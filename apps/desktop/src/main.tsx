import "@fontsource/inter/400.css";
import "@fontsource/inter/500.css";
import "@fontsource/inter/600.css";
import "@fontsource/jetbrains-mono/500.css";
import "@fontsource/jetbrains-mono/700.css";
import "@fontsource/space-grotesk/500.css";
import "@fontsource/space-grotesk/600.css";
import "./theme.css";
import "./styles.css";

import { StrictMode } from "react";
import { createRoot } from "react-dom/client";

import { App } from "./App";
import { ToastProvider } from "./ui";

const page = document.documentElement;
let settled = 0;
window.addEventListener("resize", () => {
  page.classList.add("resizing");
  clearTimeout(settled);
  settled = window.setTimeout(() => page.classList.remove("resizing"), 200);
});
// The guardian only blinks while somebody uses the window.
window.addEventListener("blur", () => page.classList.add("away"));
window.addEventListener("focus", () => page.classList.remove("away"));

const root = document.getElementById("root");
if (root) {
  createRoot(root).render(
    <StrictMode>
      <ToastProvider>
        <App />
      </ToastProvider>
    </StrictMode>,
  );
}
