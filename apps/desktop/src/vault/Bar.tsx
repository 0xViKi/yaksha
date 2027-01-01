import { listen } from "@tauri-apps/api/event";
import { Lock, LockOpen, Plus, Search } from "lucide-react";
import { useEffect, useState } from "react";

import type { Row } from "../bindings/Row";
import { duration } from "../format";
import { WindowButtons } from "../frame";
import { Button, Fuse, Panel } from "../ui";
import { CopyButtons } from "./actions";

type Clock = { locks_in: number | null; backup_problem: string | null };

/** Seconds before locking at which the warning appears and the light starts to drain. */
const WARN_AT = 30;
/** Steps in which the light drains. A few large ones are easier on an old computer than a slow change. */
const STEPS = 5;

/** The state of the vault, the way to everything, and the window's own buttons. */
export function Bar(
  { item, ask, create, lock, unsaved, shownProblem, refresh }: {
    /** The open item, for the copy buttons. */
    item: Row | undefined;
    ask: () => void;
    create: () => void;
    lock: () => void;
    unsaved: boolean;
    shownProblem: string | null;
    refresh: () => Promise<void>;
  },
) {
  return (
    <Panel as="header" className="bar" inside="bar-inside" data-tauri-drag-region>
      <LockClock refresh={refresh} unsaved={unsaved} shownProblem={shownProblem} />
      <button type="button" className="ask" title="Ctrl+K" onClick={ask}>
        <Search size={19} aria-hidden /><span>Find or do anything</span><kbd aria-hidden>Ctrl K</kbd>
      </button>
      {item && <CopyButtons row={item} bar />}
      <Button icon={Plus} title="Ctrl+N" onClick={create}>New</Button>
      <Button icon={Lock} title="Ctrl+L" onClick={lock}>Lock</Button>
      <WindowButtons />
      <Fuse />
    </Panel>
  );
}

/** Its own component, so that the rest is not drawn again every second. */
function LockClock(
  { refresh, unsaved, shownProblem }: { refresh: () => Promise<void>; unsaved: boolean; shownProblem: string | null },
) {
  const [clock, setClock] = useState<Clock | null>(null);
  useEffect(() => {
    const stop = listen<Clock>("clock", (event) => setClock(event.payload));
    return () => void stop.then((stop) => stop());
  }, []);
  const problem = clock?.backup_problem;
  useEffect(() => {
    if (problem !== undefined && problem !== shownProblem) void refresh();
  }, [problem, shownProblem, refresh]);

  const left = clock?.locks_in;
  const soon = typeof left === "number" && left <= WARN_AT;
  const step = soon ? Math.min(STEPS, Math.floor(((WARN_AT - left) / WARN_AT) * STEPS) + 1) : 0;
  useEffect(() => {
    const page = document.documentElement;
    if (step) page.dataset.drain = String(step);
    else delete page.dataset.drain;
    return () => {
      delete page.dataset.drain;
    };
  }, [step]);
  return (
    <div className="status-unlocked" data-tauri-drag-region>
      <LockOpen size={20} aria-hidden />
      <div>
        <strong>Vault unlocked</strong>
        <span className="clock">
          {left === null && "Locks with your computer"}
          {typeof left === "number" && `Locks by itself in ${duration(left)}`}
          {/* Read aloud once, not every second. */}
          <span className="only-heard" role="alert">
            {soon && `The vault locks soon.${unsaved ? " You have unsaved changes." : ""}`}
          </span>
          {soon && unsaved && <b> Save your changes</b>}
        </span>
      </div>
    </div>
  );
}
