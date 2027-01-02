import { listen } from "@tauri-apps/api/event";
import { LockOpen } from "lucide-react";
import { useEffect, useRef, useState } from "react";

import { clock as clockOf } from "../format";
import { useGaze } from "../Mark";

type Clock = { locks_in: number | null };

/** Seconds before locking at which the warning appears and the light starts to drain. */
const WARN_AT = 30;
/** Steps in which the light drains. A few large ones are easier on an old computer than a slow change. */
const STEPS = 5;

/** Shows that the vault is open and for how long, and locks it. The guardian closes its eyes when you point at it. */
export function LockControl({ lock, lockAfter, unsaved }: { lock: () => void; lockAfter: number | null; unsaved: boolean }) {
  const [clock, setClock] = useState<Clock | null>(null);
  const eyes = useRef<SVGGElement>(null);
  const button = useRef<HTMLButtonElement>(null);
  useGaze(eyes, 7, 5);
  useEffect(() => {
    const stop = listen<Clock>("clock", (event) => setClock(event.payload));
    return () => void stop.then((stop) => stop());
  }, []);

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
  const share = typeof left === "number" && lockAfter ? Math.min(1, left / lockAfter) : 1;
  useEffect(() => void button.current?.style.setProperty("--left", `${share * 100}%`), [share]);
  return (
    <div className={`lock-control ${soon && unsaved ? "wide" : ""}`}>
      <button ref={button} type="button" className="visor" aria-label="Lock now (Ctrl+L). The vault is unlocked." title="Ctrl+L" onClick={lock}>
        <span className="cell" aria-hidden>
          <svg viewBox="36 84 128 42">
            <g ref={eyes} className="gaze"><path className="eye" d="M40 90 88 103 81 119 55 114Z" /><path className="eye" d="M160 90 145 114 119 119 112 103Z" /></g>
            <path className="lids" d="M44 99Q60 118 84 111M156 99Q140 118 116 111" />
          </svg>
        </span>
        <strong className="state">Unlocked</strong>
        <strong className="act">Lock now</strong>
      </button>
      {/* Not a part of the button, or its name would be read again every second. */}
      <span className="clock">
        <LockOpen size={14} aria-hidden />
        {left === null && "No limit"}
        {typeof left === "number" && <><span className="only-heard">Locks by itself in </span>{clockOf(left)}</>}
        {soon && unsaved && <b>Save now</b>}
      </span>
      {/* Read aloud once, not every second. */}
      <span className="only-heard" role="alert">
        {soon && `The vault locks soon.${unsaved ? " You have unsaved changes." : ""}`}
      </span>
    </div>
  );
}
