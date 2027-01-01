import { HardDrive, ShieldCheck, TriangleAlert } from "lucide-react";

import type { Browse } from "../bindings/Browse";
import type { Health } from "../bindings/Health";
import type { Status } from "../bindings/Status";
import type { View } from "../bindings/View";
import { ago } from "../format";
import { call } from "../ipc";
import { Button, Panel, useAction, useToast } from "../ui";
import { CopyButtons, OpenButton } from "./actions";
import { arcs, LINE, OUTLINE } from "./hexagon";
import { recent } from "./sort";

/** Favourites that fit without pushing the rest away. */
const SHOWN = 6;

/** The first page: what you use most, and whether the vault is in good shape. */
export function Hub(
  { browse, status, health, used, choose, openBackups, refresh }: {
    browse: Browse;
    status: Status;
    health: Health | null;
    used: string[];
    choose: (view: View) => void;
    openBackups: () => void;
    refresh: () => Promise<void>;
  },
) {
  const favourites = browse.rows.filter((row) => row.favourite);
  return (
    <div className="hub set">
      <div className="hub-title">
        <h1>Favourites</h1>
        {favourites.length > SHOWN && <Button kind="link" onClick={() => choose({ kind: "favourites" })}>See all {favourites.length}</Button>}
      </div>
      {favourites.slice(0, SHOWN).map((row) => (
        <Panel key={row.id} className="item-tile" data-id={row.id} aria-label={row.title}>
          <OpenButton row={row} />
          <CopyButtons row={row} named />
        </Panel>
      ))}
      {!favourites.length && <p className="muted hub-title">Open an item and press its star to keep it here.</p>}

      <Panel className="recent" aria-labelledby="recent">
        <h2 id="recent">Used recently</h2>
        <ul>
          {recent(browse.rows, used, 5).map((row) => (
            <li key={row.id} className="row" data-id={row.id}>
              <OpenButton row={row} />
              <CopyButtons row={row} parts={["username", "password"]} />
            </li>
          ))}
        </ul>
      </Panel>
      <HealthPanel health={health} choose={choose} />
      <BackupPanel status={status} openBackups={openBackups} refresh={refresh} />
    </div>
  );
}

const TROUBLES: { kind: "weak" | "reused" | "old"; text: (n: number) => string }[] = [
  { kind: "weak", text: (n) => `${n} weak` },
  { kind: "reused", text: (n) => `${n} reused` },
  { kind: "old", text: (n) => `${n} over a year old` },
];

function HealthPanel({ health, choose }: { health: Health | null; choose: (view: View) => void }) {
  const counting = !health || health.checked < health.total_items;
  const total = health?.total ?? 0;
  const parts = health ? arcs([health.good, health.weak, health.reused, health.old]) : [];
  const troubles = TROUBLES.filter(({ kind }) => health?.[kind]);
  return (
    <Panel className="health" aria-labelledby="health" inside="stack">
      <h2 id="health">Vault health</h2>
      <svg viewBox="0 0 140 140" role="img" aria-label={`${health?.good ?? 0} of ${total} passwords are good`}>
        <path className="empty-line" d={OUTLINE} pathLength={LINE} />
        {parts.map((arc, i) => arc.length > 0 && (
          <path key={i} className={["good", "weak", "reused", "old"][i]} d={OUTLINE} pathLength={LINE}
            strokeDasharray={`${arc.length} ${LINE - arc.length}`} strokeDashoffset={-arc.from} />
        ))}
        <text x="70" y="74" className="number">{health?.good ?? 0}</text>
        <text x="70" y="93">of {total} good</text>
      </svg>
      {counting ? <p className="muted" role="status">Checking your passwords.</p> : troubles.length ? (
        <ul className="troubles">
          {troubles.map(({ kind, text }) => (
            <li key={kind}><button type="button" className={`trouble ${kind}`} onClick={() => choose({ kind })}><i aria-hidden />{text(health![kind])}</button></li>
          ))}
        </ul>
      ) : <p className="muted">{total ? "No weak, reused or old passwords." : "No passwords yet."}</p>}
    </Panel>
  );
}

function BackupPanel({ status: { backup, preferences }, openBackups, refresh }: { status: Status; openBackups: () => void; refresh: () => Promise<void> }) {
  const { run, busy, errorMessage } = useAction();
  const toast = useToast();
  return (
    <Panel className="backup" aria-labelledby="backup" inside="stack">
      <h2 id="backup">Backups</h2>
      <div className="backup-state">
        {backup.problem ? <TriangleAlert className="warn" size={22} aria-hidden /> : backup.last
          ? <ShieldCheck className="good" size={22} aria-hidden />
          : <HardDrive size={22} aria-hidden />}
        <div>
          <strong>{backup.problem ? "Look at your backups" : backup.last ? `Snapshot taken ${ago(backup.last)}` : "No snapshot yet"}</strong>
          <p className="muted">
            {backup.problem ?? (!preferences.automatic_backups
              ? "Automatic backups are off."
              : backup.same_disk
              ? "Only on this disk. Add a folder on another drive."
              : `${backup.places.filter((place) => place.complete).length} of ${backup.places.length} places are up to date.`)}
          </p>
        </div>
      </div>
      {errorMessage}
      <div className="actions">
        <Button busy={busy} onClick={() => run(async () => {
          await call("take_snapshot", { note: "" });
          toast("Snapshot taken.");
          await refresh();
        })}>Take a snapshot</Button>
        <Button kind="link" onClick={openBackups}>Open backups</Button>
      </div>
    </Panel>
  );
}
