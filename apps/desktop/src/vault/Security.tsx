import { ArrowRight, CircleCheck, CircleDashed, Clock3, CopyX, type LucideIcon, ShieldAlert, ShieldCheck, TriangleAlert } from "lucide-react";
import { useEffect, useState } from "react";

import type { Browse } from "../bindings/Browse";
import type { BrowsersView } from "../bindings/BrowsersView";
import type { Health } from "../bindings/Health";
import type { Row } from "../bindings/Row";
import type { SnapshotView } from "../bindings/SnapshotView";
import type { Status } from "../bindings/Status";
import type { View } from "../bindings/View";
import { ago, count, duration } from "../format";
import { call } from "../ipc";
import { Button, Panel } from "../ui";
import { ItemIcon, useItemActions } from "./actions";

export type Trouble = "weak" | "reused" | "old";
export const TROUBLES: Record<Trouble, { name: string; icon: LucideIcon; level: "critical" | "warning" | "info"; word: string; why: string; text: (n: number) => string }> = {
  weak: { name: "Weak", icon: ShieldAlert, level: "critical", word: "High", why: "Easy to guess. Change these first.", text: (n) => count(n, "weak password") },
  reused: { name: "Reused", icon: CopyX, level: "warning", word: "Medium", why: "If one site leaks it, the others open too.", text: (n) => count(n, "reused password") },
  old: { name: "Old", icon: Clock3, level: "info", word: "Low", why: "Not changed for over a year. Only a hint, not a fault.", text: (n) => count(n, "old password") },
};
export const KINDS = Object.keys(TROUBLES) as Trouble[];

const TICKS = 48;
/** Good, weak, reused and old as a gauge of ticks. Every kind that exists has at least one. An item can count twice, so the parts are of their own sum. */
export function HealthBar({ health }: { health: Health | null }) {
  const parts: [string, number][] = health ? [["good", health.good], ...KINDS.map((kind): [string, number] => [kind, health[kind]])] : [];
  const sum = parts.reduce((sum, [, n]) => sum + n, 0);
  const bad = parts.slice(1).flatMap(([kind, n]) => Array<string>(n ? Math.max(1, Math.round((n / sum) * TICKS)) : 0).fill(kind));
  const ticks = sum ? [...Array<string>(health!.good ? Math.max(1, TICKS - bad.length) : 0).fill("good"), ...bad] : [];
  return (
    <div className="health-bar" role="img" aria-label={`${health?.good ?? 0} of ${health?.total ?? 0} passwords have no finding`}>
      {ticks.map((kind, i) => <i key={i} className={kind} style={{ "--i": i } as React.CSSProperties} />)}
    </div>
  );
}

export type Event = { at: number; text: string; about: string; icon: LucideIcon };
/** Only what the app really knows: snapshots, changed items, and logins given to browsers. */
export function useEvents(rows: Row[] | undefined, last: number | null): Event[] {
  const [snapshots, setSnapshots] = useState<SnapshotView[]>([]);
  const [browsers, setBrowsers] = useState<BrowsersView | null>(null);
  useEffect(() => void call("snapshots").then(setSnapshots, () => {}), [last]);
  useEffect(() => void call("browsers").then(setBrowsers, () => {}), []);
  return [
    ...snapshots.slice(0, 6).map((snapshot): Event => ({ at: snapshot.made, text: "Snapshot taken", about: snapshot.changed === null ? "The first one" : snapshot.changed ? count(snapshot.changed, "item changed", "items changed") : "Nothing had changed", icon: ShieldCheck })),
    ...(browsers?.filled ?? []).map((filled): Event => ({ at: filled.at, text: `${filled.code ? "Code" : "Login"} given to ${filled.browser}`, about: filled.title, icon: ArrowRight })),
    ...(rows ?? []).toSorted((a, b) => b.modified - a.modified).slice(0, 6).map((row): Event => ({ at: row.modified, text: "Item changed", about: row.title, icon: Clock3 })),
  ].toSorted((a, b) => b.at - a.at).slice(0, 9);
}

export function Timeline({ events, most }: { events: Event[]; most: number }) {
  return (
    <ol className="events">
      {events.slice(0, most).map(({ at, text, about, icon: Icon }, i) => (
        <li key={i}><span className="event-icon"><Icon size={15} aria-hidden /></span><span><strong>{text}</strong><small>{about}</small></span><time>{ago(at)}</time></li>
      ))}
      {!events.length && <li className="muted">Nothing yet.</li>}
    </ol>
  );
}

export function Security({ status, browse, health, choose, settings, backups }: {
  status: Status;
  browse: Browse | null;
  health: Health | null;
  choose: (view: View) => void;
  settings: (section: "locking" | "copying" | "browsers") => void;
  backups: () => void;
}) {
  const { open } = useItemActions();
  const [found, setFound] = useState<Partial<Record<Trouble, Row[]>>>({});
  const [at, setAt] = useState<Trouble | null>(null);
  useEffect(() => {
    let current = true;
    for (const kind of KINDS) void call("browse", { query: { view: { kind }, text: "" } }).then(({ rows }) => current && setFound((found) => ({ ...found, [kind]: rows })), () => {});
    return () => {
      current = false;
    };
  }, [browse]);
  const events = useEvents(browse?.rows, status.backup.last);
  const counting = !health || health.checked < health.total_items;
  const kinds = KINDS.filter((kind) => health?.[kind]);
  const shown = at && kinds.includes(at) ? at : kinds[0];
  const { preferences, backup } = status;
  const protections: [string, string, boolean, () => void][] = [
    ["Locks by itself", preferences.lock_after ? `After ${duration(preferences.lock_after)} without use` : "Only when the screen sleeps or locks", !!preferences.lock_after, () => settings("locking")],
    ["Clears the clipboard", preferences.clear_clipboard_after ? `After ${duration(preferences.clear_clipboard_after)}` : "Only when the vault locks", !!preferences.clear_clipboard_after, () => settings("copying")],
    ["Backups on another drive", backup.same_disk ? "All copies are on this disk" : `${backup.places.filter((place) => place.complete).length} of ${backup.places.length} places are up to date`, !backup.same_disk && !backup.problem, backups],
  ];
  return (
    <main className="security page">
      <header className="page-head"><div><h1>Security Centre</h1><p className="muted">{counting ? "Checking your passwords." : "Checked on this computer just now. Nothing was sent anywhere."}</p></div></header>
      <div className="security-grid">
        <Panel className="overview" aria-label="Password health">
          <div className="overview-row">
            <p className="figure"><b>{health?.good ?? 0}</b><span>of {health?.total ?? 0} passwords<br />have no finding</span></p>
            <HealthBar health={health} />
            <ul className="tallies">
              <li data-kind="good"><i className="dot good" /><span>No finding</span><b>{health?.good ?? 0}</b></li>
              {KINDS.map((kind) => <li key={kind} data-kind={kind}><i className={`dot ${kind}`} /><span>{TROUBLES[kind].name}</span><b>{health?.[kind] ?? 0}</b></li>)}
            </ul>
          </div>
        </Panel>

        <Panel className="actions-centre" aria-labelledby="todo">
          <h2 id="todo">What to do first</h2>
          {kinds.length ? (
            <>
              <div className="finding-tabs" role="tablist" aria-label="Findings">
                {kinds.map((kind) => {
                  const { icon: Icon, level, word, name } = TROUBLES[kind];
                  return (
                    <button key={kind} type="button" role="tab" aria-selected={kind === shown} className={level} onClick={() => setAt(kind)}>
                      <Icon size={18} aria-hidden /><span><strong>{`${health![kind]} ${name.toLowerCase()}`}</strong><small>{word} priority</small></span>
                    </button>
                  );
                })}
              </div>
              {shown && (
                <div role="tabpanel">
                  <p className="muted">{TROUBLES[shown].why}</p>
                  <ul className="findings">
                    {(found[shown] ?? []).slice(0, 4).map((row) => (
                      <li key={row.id} className="row" data-id={row.id}>
                        <ItemIcon row={row} /><span className="texts"><span className="title">{row.title}</span><span className="subtitle">{row.subtitle}</span></span>
                        <Button onClick={() => open(row.id)}>Review</Button>
                      </li>
                    ))}
                  </ul>
                  {(found[shown]?.length ?? 0) > 4 && <Button kind="link" onClick={() => choose({ kind: shown })}>See all {found[shown]!.length}</Button>}
                </div>
              )}
            </>
          ) : <p className="clear"><CircleCheck size={20} aria-hidden />{counting ? "Still checking." : "No weak, reused or old passwords."}</p>}
        </Panel>

        <Panel className="protections" aria-labelledby="protections">
          <h2 id="protections">Protection on this computer</h2>
          <ul>
            {protections.map(([name, text, good, go]) => (
              <li key={name}>
                {good ? <CircleCheck className="good" size={19} role="img" aria-label="Good" /> : <TriangleAlert className="warn" size={19} role="img" aria-label="Look at this" />}
                <span><strong>{name}</strong><small>{text}</small></span><Button kind="link" onClick={go}>Change</Button>
              </li>
            ))}
          </ul>
        </Panel>

        <Panel className="unavailable" aria-labelledby="unavailable">
          <h2 id="unavailable">Not checked</h2>
          <ul>
            <li><CircleDashed size={19} aria-hidden /><span><strong>Leaked passwords</strong><small>This would need the internet. The app makes no connections.</small></span></li>
            <li><CircleDashed size={19} aria-hidden /><span><strong>Failed unlock attempts</strong><small>The vault doesn't record them yet.</small></span></li>
            <li><CircleDashed size={19} aria-hidden /><span><strong>Other devices</strong><small>Your vault is only on this computer.</small></span></li>
          </ul>
        </Panel>

        <Panel className="activity" aria-labelledby="activity"><h2 id="activity">Recent activity</h2><Timeline events={events} most={6} /></Panel>
      </div>
    </main>
  );
}
