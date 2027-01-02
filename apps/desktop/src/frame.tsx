// The window around the page: its size, its own buttons, and whether the desktop shows through.
import { getCurrentWindow } from "@tauri-apps/api/window";
import { Minus, Square, X } from "lucide-react";
import { createContext, type ReactNode, useCallback, useContext, useLayoutEffect, useSyncExternalStore } from "react";

import type { Preferences } from "./bindings/Preferences";
import { call } from "./ipc";
import { IconButton } from "./ui";

/** Whether the system draws a frame, so that the page needs no window buttons. */
const Framed = createContext(false);
export const useFramed = () => useContext(Framed);

export function Frame({ preferences, children }: { preferences: Preferences | undefined; children: ReactNode }) {
  const solid = useMedia("(prefers-reduced-transparency: reduce)");
  return <Framed value={solid || !!preferences?.normal_window || !!preferences?.solid_panels}>{children}</Framed>;
}

/** Also right when the window changes its size while the page is being drawn, as it does after unlocking. */
export function useMedia(query: string): boolean {
  const subscribe = useCallback((update: () => void) => {
    const media = matchMedia(query);
    media.addEventListener("change", update);
    return () => media.removeEventListener("change", update);
  }, [query]);
  return useSyncExternalStore(subscribe, () => matchMedia(query).matches);
}

/** What the window was last fitted to. */
let shape: "box" | "vault" | null = null;
/** Milliseconds to wait for the system to report the new size, if it changes at all. */
const RESIZE_TIME = 150;

/** Hides the page while the window jumps to another shape, so that nobody sees it squeezed or cut off. */
function hideUntil(fitted: Promise<unknown>) {
  const { classList } = document.documentElement;
  classList.add("shaping");
  const resized = new Promise((done) => window.addEventListener("resize", done, { once: true }));
  const late = () => new Promise((done) => setTimeout(done, RESIZE_TIME));
  void fitted.then(() => Promise.race([resized, late()]), late)
    // The page needs a moment to draw itself in the new size.
    .then(() => setTimeout(() => classList.remove("shaping"), 50));
}

/** Fits the window around a box of this size, or opens it up for the vault with `null`. */
export function useWindowSize(size: [number, number] | null | undefined) {
  const framed = useFramed();
  const [width, height] = size ?? [];
  const wanted = size !== undefined;
  useLayoutEffect(() => {
    if (!wanted) {
      // A page that just started. Its first size follows at once.
      if (!shape) document.documentElement.classList.add("shaping");
      return;
    }
    const boxed: [number, number] | null = width && height ? [width, height] : null;
    const fitted = call("fit_window", { size: boxed, solid: framed });
    const next = boxed ? "box" : "vault";
    if (next !== shape) hideUntil(fitted);
    shape = next;
    void fitted.then(
      // Without see-through windows the corners around the box would be black.
      (seeThrough) => document.documentElement.classList.toggle("opaque", framed || !seeThrough),
      () => document.documentElement.classList.add("opaque"),
    );
  }, [wanted, width, height, framed]);
}

export function CloseButton({ name = "Close Yaksha" }: { name?: string }) {
  return useFramed() ? null : <IconButton className="bare" icon={X} label={name} onClick={() => void getCurrentWindow().close()} />;
}

export function WindowButtons() {
  if (useFramed()) return null;
  const window = getCurrentWindow();
  return (
    <div className="window-buttons">
      <IconButton className="bare" icon={Minus} label="Minimise" onClick={() => void window.minimize()} />
      <IconButton className="bare small" icon={Square} label="Maximise" onClick={() => void window.toggleMaximize()} />
      <CloseButton />
    </div>
  );
}
