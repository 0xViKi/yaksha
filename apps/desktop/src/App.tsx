import { useCallback, useEffect, useState } from "react";

import type { Status } from "./bindings/Status";
import { Frame } from "./frame";
import { asError, call } from "./ipc";
import { ConfirmKey } from "./locked/ConfirmKey";
import { Create } from "./locked/Create";
import { Locked } from "./locked/Locked";
import { Scene } from "./locked/Scene";
import { Message } from "./ui";
import { Vault } from "./vault/Vault";

/** Milliseconds between two reports that the user is active. */
const REPORT_EVERY = 5000;

export function App() {
  const [status, setStatus] = useState<Status | null>(null);
  const [error, setError] = useState("");
  // Opened a backup on the welcome screen, and now has to replace the forgotten password.
  const [restoredKey, setRestoredKey] = useState("");
  const refresh = useCallback(async () => {
    try {
      setStatus(await call("status"));
    } catch (cause) {
      setError(asError(cause).message);
    }
  }, []);
  useEffect(() => void refresh(), [refresh]);
  useAppearance(status);
  useActivity(status?.screen === "open" || status?.screen === "confirm_key");

  return <Frame preferences={status?.preferences}>{screen()}</Frame>;

  function screen() {
  if (error) return <Scene title="Yaksha can't start"><Message>{error}</Message></Scene>;
  switch (status?.screen) {
    case undefined:
      return null;
    case "welcome":
      return <Create first notice={status.notice} refresh={refresh} onRestored={(key) => setRestoredKey(key ?? "")} />;
    case "locked":
      return <Locked status={status} startKey={restoredKey} refresh={refresh} />;
    case "confirm_key":
      return <ConfirmKey refresh={refresh} />;
    case "open":
      return <Vault status={status} refresh={refresh} />;
  }
  }
}

/** The lock screen is always dark, so that locked and unlocked never look alike. */
function useAppearance(status: Status | null) {
  const open = status?.screen === "open";
  const preferences = status?.preferences;
  useEffect(() => {
    if (!preferences) return;
    const system = matchMedia("(prefers-color-scheme: light)");
    const page = document.documentElement;
    const apply = () => {
      const light = preferences.theme === "light" || (preferences.theme === "system" && system.matches);
      page.dataset.theme = open && light ? "light" : "dark";
    };
    apply();
    page.dataset.accent = preferences.accent;
    page.dataset.panels = preferences.panels;
    page.dataset.buttons = preferences.buttons;
    page.dataset.logo = preferences.logo;
    page.classList.toggle("dimming", preferences.dimming);
    page.classList.toggle("solid", preferences.solid_panels);
    page.classList.toggle("still", preferences.less_motion);
    page.style.fontSize = `${preferences.text_size}%`;
    system.addEventListener("change", apply);
    return () => system.removeEventListener("change", apply);
  }, [open, preferences]);
}

function useActivity(active: boolean) {
  useEffect(() => {
    if (!active) return;
    let last = 0;
    const report = () => {
      const now = Date.now();
      if (now - last < REPORT_EVERY) return;
      last = now;
      void call("touch");
    };
    const events = ["pointermove", "pointerdown", "keydown", "wheel"];
    for (const event of events) window.addEventListener(event, report, { passive: true, capture: true });
    return () => {
      for (const event of events) window.removeEventListener(event, report, { capture: true });
    };
  }, [active]);
}
