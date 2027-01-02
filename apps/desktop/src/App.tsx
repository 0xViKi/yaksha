import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { useCallback, useEffect, useState } from "react";

import type { Status } from "./bindings/Status";
import { Frame } from "./frame";
import { duration } from "./format";
import { asError, call } from "./ipc";
import { ConfirmKey } from "./locked/ConfirmKey";
import { Create } from "./locked/Create";
import { Locked } from "./locked/Locked";
import { QuickGenerator } from "./locked/QuickGenerator";
import { Scene } from "./locked/Scene";
import { Button, Dialog, Message } from "./ui";
import { Pairing, Wishes } from "./vault/Browsers";
import { Vault } from "./vault/Vault";

/** Whether this is the generator's own window. */
const GENERATOR = getCurrentWindow().label === "generator";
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
  // A browser can ask for another website while the generator's window is open.
  useEffect(() => {
    if (!GENERATOR) return;
    const stop = listen("browsers", () => void refresh());
    return () => void stop.then((stop) => stop());
  }, [refresh]);
  useAppearance(status, !GENERATOR);
  useActivity(status?.screen === "open" || status?.screen === "confirm_key");

  if (GENERATOR) {
    const { screen, wish } = status ?? {};
    return (
      <Frame preferences={status?.preferences}>
        {error && <Scene title="Yaksha can't open its generator"><Message>{error}</Message></Scene>}
        {status && screen === "locked" && <Locked only status={status} refresh={refresh} />}
        {screen === "open" && wish?.kind === "new_login" && <QuickGenerator key={wish.number} wish={wish} />}
      </Frame>
    );
  }
  return (
    <Frame preferences={status?.preferences}>
      {screen()}
      {/* Right after unlocking, the old page is about to go, and an answer given there would be lost. */}
      {status?.screen === "open" && <><Pairing /><Wishes /></>}
      {status && <KeepsRunning lockAfter={status.preferences.lock_after} open={status.screen === "open"} />}
    </Frame>
  );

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

/** Says once that closing the window does not end Yaksha. Rust decides when. */
function KeepsRunning({ lockAfter, open }: { lockAfter: number | null; open: boolean }) {
  const [asked, setAsked] = useState(false);
  useEffect(() => {
    const stop = listen("closing", () => setAsked(true));
    return () => void stop.then((stop) => stop());
  }, []);
  // Without a tray there is no other way to end Yaksha. The open vault asks about unsaved changes first.
  useEffect(() => {
    if (open) return;
    const quit = (event: KeyboardEvent) => {
      if ((event.ctrlKey || event.metaKey) && !event.altKey && event.key.toLowerCase() === "q") void call("quit");
    };
    window.addEventListener("keydown", quit);
    return () => window.removeEventListener("keydown", quit);
  }, [open]);
  if (!asked) return null;
  return (
    <Dialog title="Yaksha keeps running" onClose={() => setAsked(false)}>
      <p>
        Without its window, Yaksha stays in the tray, near the clock. Open it from there, or start it again.
        {open && ` Your vault stays open${lockAfter ? ` until nobody has used it for ${duration(lockAfter)}` : " until the screen sleeps"}, and locks when the computer sleeps or its screen locks.`}
      </p>
      <p className="muted">You can change this in Settings, under Security.</p>
      <footer>
        <Button onClick={() => void call("quit")}>Quit instead</Button>
        <Button kind="primary" onClick={() => {
          setAsked(false);
          void getCurrentWindow().close();
        }}>Close the window</Button>
      </footer>
    </Dialog>
  );
}

/** Whether now is between two times of the day, such as 07:00 and 19:00. The second may be after midnight. */
function isDay(from: string, to: string, now = new Date().toTimeString().slice(0, 5)) {
  return from <= to ? now >= from && now < to : now >= from || now < to;
}

/** What stands alone on the desktop is always dark, so that locked and unlocked never look alike. */
function useAppearance(status: Status | null, whole: boolean) {
  const open = whole && status?.screen === "open";
  const preferences = status?.preferences;
  useEffect(() => {
    if (!preferences) return;
    const system = matchMedia("(prefers-color-scheme: light)");
    const page = document.documentElement;
    const apply = () => {
      const light = preferences.theme === "light" || (preferences.theme === "system" && system.matches)
        || (preferences.theme === "scheduled" && isDay(preferences.light_from, preferences.light_to));
      page.dataset.theme = open && light ? "light" : "dark";
    };
    apply();
    page.dataset.accent = preferences.accent;
    page.classList.toggle("solid", preferences.solid_panels);
    page.classList.toggle("still", preferences.less_motion);
    page.dataset.density = preferences.density;
    page.style.fontSize = `${preferences.text_size}%`;
    system.addEventListener("change", apply);
    // Once a minute is enough to change at the chosen time, and only with a schedule.
    const timer = preferences.theme === "scheduled" ? setInterval(apply, 60000) : undefined;
    return () => {
      system.removeEventListener("change", apply);
      clearInterval(timer);
    };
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
