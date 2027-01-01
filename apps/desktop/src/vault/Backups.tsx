import { Check as Tick, FolderPlus, GitCommitHorizontal, HardDrive, Laptop, ShieldCheck, Undo2 } from "lucide-react";
import { useCallback, useEffect, useState } from "react";

import type { BackupSource } from "../bindings/BackupSource";
import type { BackupView } from "../bindings/BackupView";
import type { Change } from "../bindings/Change";
import type { Changes } from "../bindings/Changes";
import type { CheckView } from "../bindings/CheckView";
import type { Found } from "../bindings/Found";
import type { Now } from "../bindings/Now";
import type { PastItem } from "../bindings/PastItem";
import type { PlaceProblem } from "../bindings/PlaceProblem";
import type { PlaceView } from "../bindings/PlaceView";
import type { PlaceWarning } from "../bindings/PlaceWarning";
import type { Report } from "../bindings/Report";
import type { SnapshotView } from "../bindings/SnapshotView";
import type { Status } from "../bindings/Status";
import { ago, count, day, moment, size } from "../format";
import { call, changePreferences } from "../ipc";
import { AFTER_LOCK } from "../locked/Locked";
import { SecretEntry, type SecretValue } from "../locked/SecretEntry";
import { Button, Check, Confirm, Dialog, Form, Message, Panel, TextField, useAction, useToast } from "../ui";

type Testing = { source: BackupSource; name: string };

/** The history of the vault, and where it is kept. */
export function Backups({ status, refresh, changed }: { status: Status; refresh: () => Promise<void>; changed: () => void }) {
  const { backup, preferences } = status;
  const [snapshots, setSnapshots] = useState<SnapshotView[] | null>(null);
  const [chosen, setChosen] = useState<number | null>(null);
  const [taking, setTaking] = useState(false);
  const [check, setCheck] = useState<CheckView | null>(null);
  const [testing, setTesting] = useState<Testing | null>(null);
  /** The snapshot to restore, or `null` to choose after locking. */
  const [restoring, setRestoring] = useState<{ sequence: number | null } | null>(null);
  const list = useAction();
  const checking = useAction();
  const toast = useToast();
  const load = list.run;
  // The status is a new object each time something about the backups changed.
  useEffect(() => void load(async () => setSnapshots(await call("snapshots"))), [backup, load]);
  useEffect(() => setCheck(null), [backup.last]);

  const at = Math.max(0, snapshots?.findIndex((snapshot) => snapshot.sequence === chosen) ?? 0);
  const shown = snapshots?.[at];
  return (
    <main className="backups set" aria-label="Backups">
      <Panel className="snapshots" aria-labelledby="snapshots" inside="stack">
        <h1 id="snapshots">Backups</h1>
        <p className="muted">A snapshot keeps the vault as it is at one moment. Each one is linked to the one before it, so a change or a gap shows.</p>
        <div className="actions">
          <Button kind="primary" icon={GitCommitHorizontal} onClick={() => setTaking(true)}>Take a snapshot</Button>
          <Button icon={ShieldCheck} busy={checking.busy} disabled={!snapshots?.length}
            onClick={() => checking.run(async () => setCheck(await call("check_history")))}>Check all</Button>
        </div>
        {checking.errorMessage}
        {check && <CheckResult check={check} />}
        {list.errorMessage}
        {snapshots?.length === 0 && <p className="quiet">None yet. Yaksha takes the first one within a minute.</p>}
        <ol className={`timeline ${check ? "checked" : ""}`} aria-label="Snapshots">
          {snapshots?.map((snapshot, i) => (
            <li key={snapshot.sequence} style={{ "--i": Math.min(i, 30) } as React.CSSProperties}>
              <button type="button" aria-pressed={i === at} onClick={() => setChosen(snapshot.sequence)}>
                <i className="knot" aria-hidden>{check && <Tick size={12} strokeWidth={4} />}</i>
                <span>
                  <strong>{moment(snapshot.made)}</strong>
                  <span className="muted">{snapshot.note ? `“${snapshot.note}”` : snapshot.manual ? "Taken by you" : "Automatic"}</span>
                </span>
                <span className="amount-changed">{changedText(snapshot)}</span>
              </button>
            </li>
          ))}
        </ol>
      </Panel>

      <div className="beside set">
        {shown && (
          <Snapshot key={shown.sequence} snapshot={shown} before={snapshots?.[at + 1]} changed={changed}
            test={() => setTesting({ source: { kind: "snapshot", value: shown.sequence }, name: `the snapshot of ${moment(shown.made)}` })}
            restore={() => setRestoring({ sequence: shown.sequence })} />
        )}
        <Places status={status} refresh={refresh} />
        <Copies status={status} test={setTesting} restore={() => setRestoring({ sequence: null })} />
        <Panel className="automatic" inside="stack" aria-label="Automatic backups">
          <Check label="Back up by itself" checked={preferences.automatic_backups}
            hint="A minute after your last change, and at least every 15 minutes while you work. Only changes are stored."
            onChange={(automatic_backups) => void changePreferences({ automatic_backups }).then(refresh, () => toast("That didn't work. Try again."))} />
          <p className="quiet">
            Yaksha keeps every snapshot for a day, then one a day for a month, one a week for 12 weeks and one a month for a year. The ones
            you take stay. Without your password, someone with the files sees only how many items there are, their sizes and the times.
          </p>
        </Panel>
      </div>

      {taking && <TakeSnapshot onClose={() => setTaking(false)} done={async () => {
        setChosen(null);
        toast("Snapshot taken.");
        await refresh();
      }} />}
      {testing && <TestBackup {...testing} onClose={() => setTesting(null)} />}
      {restoring && (
        <Confirm title="Restore the whole vault?" yes="Lock and continue"
          text="Yaksha locks the vault first. The backup becomes a new vault beside it, and this one stays as it is."
          action={async () => {
            sessionStorage.setItem(AFTER_LOCK, restoring.sequence === null ? "restore" : `restore:${restoring.sequence}`);
            await call("lock");
          }} onClose={() => setRestoring(null)} />
      )}
    </main>
  );
}

function changedText({ changed, items }: SnapshotView): string {
  if (changed === null) return count(items, "item");
  return changed ? `${changed} changed` : "No items changed";
}

const FOUND: Record<Found, string> = {
  good: "is complete",
  behind: "is good, but doesn't have the newest snapshots yet",
  away: "is not connected, so it was not checked",
  damaged: "is damaged. Yaksha replaces it with the next snapshot",
  other: "could not be read",
};

function CheckResult({ check }: { check: CheckView }) {
  return (
    <Message kind="info">
      <span role="status">{`All ${count(check.snapshots, "snapshot")} here are complete, unchanged and in order.`}</span>
      {check.places.map(({ folder, found }) => (
        <p key={folder}><span className="path">{folder}</span>{` ${FOUND[found]}.`}</p>
      ))}
    </Message>
  );
}

const CHANGES: Record<Change, [sign: string, text: string]> = {
  added: ["+", "added"],
  changed: ["~", "changed"],
  trashed: ["−", "moved to Trash"],
  restored: ["+", "taken out of Trash"],
  deleted: ["−", "deleted forever"],
};
const NOW: Record<Now, string> = {
  same: "",
  different: "is different now",
  in_trash: "is in Trash now",
  gone: "is no longer in the vault",
};

function Snapshot(
  { snapshot, before, changed, test, restore }: {
    snapshot: SnapshotView;
    before?: SnapshotView;
    changed: () => void;
    test: () => void;
    restore: () => void;
  },
) {
  const { sequence } = snapshot;
  const [changes, setChanges] = useState<Changes | null>(null);
  const [items, setItems] = useState<PastItem[]>([]);
  const { run, busy, errorMessage } = useAction();
  const toast = useToast();
  const compare = useCallback(async () => setItems(await call("snapshot_items", { sequence })), [sequence]);
  useEffect(() => void run(async () => {
    setChanges(await call("snapshot_changes", { sequence }));
    await compare();
  }), [sequence, compare, run]);

  const other = items.filter((item) => item.now !== "same");
  return (
    <Panel className="snapshot" aria-labelledby="snapshot" inside="stack">
      <div>
        <h2 id="snapshot">{moment(snapshot.made)}</h2>
        {snapshot.note && <p className="note">{snapshot.note}</p>}
        <p className="muted">
          {`Fingerprint `}<span className="print">{snapshot.fingerprint}</span>
          {before ? <>{`, follows `}<span className="print">{before.fingerprint}</span></> : ", the oldest one"}
        </p>
      </div>
      {errorMessage}
      {changes && (
        <div>
          <h3>What changed</h3>
          {snapshot.changed === null && <p className="muted">{`The first snapshot. It holds the whole vault: ${count(snapshot.items, "item")}.`}</p>}
          <ul className="changes">
            {snapshot.changed !== null && changes.items.map(({ title, change }, i) => (
              <li key={i} className={change}><b aria-hidden>{CHANGES[change][0]}</b><span>{title}</span><span className="muted">{CHANGES[change][1]}</span></li>
            ))}
            {snapshot.changed !== null && changes.folders && <li className="changed"><b aria-hidden>~</b><span>Folders, tags or favourites</span><span className="muted">changed</span></li>}
            {changes.locks && <li className="changed"><b aria-hidden>~</b><span>Password or recovery key</span><span className="muted">changed</span></li>}
          </ul>
          {snapshot.changed !== null && !changes.items.length && !changes.folders && !changes.locks && <p className="muted">Nothing.</p>}
        </div>
      )}
      {changes && (
        <div>
          <h3>Compared with now</h3>
          <ul className="changes">
            {other.map((item) => (
              <li key={item.id}>
                <span>{item.title}<span className="muted">{` ${NOW[item.now]}`}</span></span>
                <Button icon={Undo2} disabled={busy} aria-label={`Bring back ${item.title}`} onClick={() => run(async () => {
                  await call("bring_back", { sequence, id: item.id });
                  toast(`“${item.title}” is back as it was.`);
                  changed();
                  await compare();
                })}>Bring back</Button>
              </li>
            ))}
          </ul>
          <p className="muted">
            {other.length
              ? "Bringing an item back adds it as the newest version. Nothing is lost."
              : items.length ? `The vault still has ${items.length === 1 ? "this item" : `these ${items.length} items`}, unchanged.` : "This snapshot holds no items."}
          </p>
        </div>
      )}
      <div className="actions">
        <Button onClick={test}>Test this snapshot</Button>
        <Button onClick={restore}>Restore the whole vault</Button>
      </div>
    </Panel>
  );
}

const PROBLEMS: Record<PlaceProblem, string> = {
  away: "Not connected.",
  full: "This drive is full. Make room, and Yaksha tries again.",
  in_use: "Another program uses the file there. Yaksha tries again.",
  conflict: "Another copy of this vault sent its own snapshots there, so Yaksha changed nothing.",
  failed: "Yaksha couldn't write there. It tries again.",
};
const WARNINGS: Record<PlaceWarning, string> = {
  went_back: "The history here was older than when Yaksha last saw it. Someone or something put an old copy back. Yaksha has added what it still had.",
  gone: "The history was missing here. Yaksha has sent it again.",
  damaged: "The history here was damaged. Yaksha has replaced it with a good one.",
};
const NOTICES = {
  repaired: "Yaksha's own copy of the history was damaged. It is repaired from another place.",
  restarted: "The history could not be read, so Yaksha has started a new one. Older snapshots are not in this list.",
};

function Places({ status: { backup }, refresh }: { status: Status; refresh: () => Promise<void> }) {
  const [removing, setRemoving] = useState<number | null>(null);
  const [replacing, setReplacing] = useState<number | null>(null);
  const { run, errorMessage } = useAction();
  const act = (action: () => Promise<unknown>) => run(async () => {
    await action();
    await refresh();
  });
  const only = backup.places.length === 1;
  return (
    <Panel className="kept" aria-labelledby="kept" inside="stack">
      <div>
        <h2 id="kept">Where it is kept</h2>
        <p className="muted">Every place has the complete history. A drive that was away catches up when it returns.</p>
      </div>
      {backup.notice && (
        <Message>{NOTICES[backup.notice]} <Button kind="link" onClick={() => act(() => call("dismiss_warning", { index: 0 }))}>Got it</Button></Message>
      )}
      {backup.same_disk && (
        <Message>{only ? "Your vault and its backup are on the same disk." : "All of these are on the same disk as your vault."} If it breaks, you lose both. Add a folder on another drive, such as a USB stick that you usually keep unplugged.</Message>
      )}
      <ul className="place-list">
        {backup.places.map((place, index) => {
          const Icon = place.own ? Laptop : HardDrive;
          return (
            <li key={place.folder} className="inner">
              <Icon size={22} aria-hidden />
              <div>
                <strong className={place.own ? "" : "path"}>{place.own ? "Yaksha's own folder" : place.folder}</strong>
                <p className={place.problem && place.problem !== "away" || place.overdue || place.test_failed ? "warn" : "muted"}>{placeText(place)}</p>
                {place.warning && (
                  <p>{WARNINGS[place.warning]} <Button kind="link" onClick={() => act(() => call("dismiss_warning", { index }))}>Got it</Button></p>
                )}
                <div className="links">
                  {place.problem === "conflict" && <Button kind="link" onClick={() => setReplacing(index)}>Start again there</Button>}
                  {place.problem !== "away" && <Button kind="link" aria-label={`Show ${place.own ? "Yaksha's own folder" : place.folder}`}
                    onClick={() => run(() => call("show_place", { index }))}>Show</Button>}
                  {!place.own && <Button kind="link" aria-label={`Remove ${place.folder}`} onClick={() => setRemoving(index)}>Remove</Button>}
                </div>
              </div>
            </li>
          );
        })}
      </ul>
      {errorMessage}
      <div className="actions">
        <Button kind={backup.same_disk ? "primary" : "plain"} icon={FolderPlus} onClick={() => act(() => call("add_place"))}>Add a place</Button>
      </div>
      {removing !== null && (
        <Confirm title="Stop using this place?" yes="Stop using it"
          text={<>Yaksha sends no more backups to <span className="path">{backup.places[removing]?.folder}</span>. The files there stay, until you delete them yourself.</>}
          action={async () => {
            await call("remove_place", { index: removing });
            await refresh();
          }} onClose={() => setRemoving(null)} />
      )}
      {replacing !== null && (
        <Confirm title="Start again in this place?" yes="Start again"
          text="Yaksha keeps the other history there under another name, and sends the one from this computer."
          action={async () => {
            await call("reset_place", { index: replacing });
            await refresh();
          }} onClose={() => setReplacing(null)} />
      )}
    </Panel>
  );
}

function placeText({ problem, overdue, complete, sent, tested, test_failed }: PlaceView): string {
  const until = sent === null ? "" : ` It has everything up to ${moment(sent)}.`;
  if (problem === "away") return `${PROBLEMS.away}${until}${overdue ? " That is over two weeks ago, so connect it soon." : ""}`;
  if (problem) return PROBLEMS[problem];
  if (test_failed) return "A vault restored from here did not open. Use another place, and replace this drive.";
  if (!complete) return "Catching up.";
  return tested === null ? "Up to date." : `Up to date. A test restore worked ${ago(tested)}.`;
}

function Copies({ status: { backup }, test, restore }: { status: Status; test: (testing: Testing) => void; restore: () => void }) {
  const [copies, setCopies] = useState<BackupView[] | null>(null);
  const [all, setAll] = useState(false);
  const { run, errorMessage } = useAction();
  useEffect(() => void run(async () => setCopies(await call("backups"))), [backup, run]);
  const shown = (all ? copies : copies?.slice(0, 4)) ?? [];
  return (
    <Panel className="copies" aria-labelledby="copies" inside="stack">
      <div>
        <h2 id="copies">Full copies</h2>
        <p className="muted">Once a week Yaksha also saves an ordinary vault file, in case the history is ever damaged.</p>
      </div>
      {errorMessage}
      <ul className="copy-list">
        {shown.map((copy) => (
          <li key={copy.file} className="inner">
            <span><strong>{moment(copy.made)}</strong> <span className="muted">{size(copy.bytes)}</span></span>
            <Button aria-label={`Test the copy of ${moment(copy.made)}`}
              onClick={() => test({ source: { kind: "listed", value: copy.file }, name: `the copy of ${moment(copy.made)}` })}>Test</Button>
          </li>
        ))}
      </ul>
      {copies?.length === 0 && <p className="quiet">None yet.</p>}
      <div className="links">
        {copies && copies.length > shown.length && <Button kind="link" onClick={() => setAll(true)}>{`Show all ${copies.length}`}</Button>}
        <Button kind="link" onClick={restore}>Restore a backup</Button>
      </div>
    </Panel>
  );
}

function TakeSnapshot({ onClose, done }: { onClose: () => void; done: () => Promise<void> }) {
  const [note, setNote] = useState("");
  const { run, busy, errorMessage } = useAction();
  return (
    <Dialog title="Take a snapshot" onClose={onClose}>
      <Form onSubmit={() => run(async () => {
        await call("take_snapshot", { note });
        onClose();
        await done();
      })}>
        <TextField label="Note" hint="Optional and encrypted. It helps you find this moment again." maxLength={200} autoFocus
          value={note} onChange={(event) => setNote(event.target.value)} />
        {errorMessage}
        <footer>
          <Button onClick={onClose}>Cancel</Button>
          <Button kind="primary" type="submit" busy={busy}>Take it</Button>
        </footer>
      </Form>
    </Dialog>
  );
}

function TestBackup({ source, name, onClose }: Testing & { onClose: () => void }) {
  const [secret, setSecret] = useState<SecretValue>({ text: "", recoveryKey: false });
  const [report, setReport] = useState<Report | null>(null);
  const { run, busy, blocked, errorMessage } = useAction();
  return (
    <Dialog title="Test this backup" onClose={onClose}>
      {report ? (
        <>
          <Message kind="info">
            <strong>This backup works.</strong>
            {` It holds ${count(report.items, "item")}${report.last_modified === null ? "" : `, last changed on ${day(report.last_modified)}`}.`}
          </Message>
          <footer><Button kind="primary" onClick={onClose}>Done</Button></footer>
        </>
      ) : (
        <Form onSubmit={() => run(async () => setReport(await call("test_backup", { source, secret: secret.text, recoveryKey: secret.recoveryKey })))}>
          <p>{`Yaksha restores ${name} to a temporary file, checks it, and removes the file again. This also shows that you still know the password.`}</p>
          <SecretEntry value={secret} onChange={setSecret} />
          {errorMessage}
          <footer><Button kind="primary" type="submit" busy={busy} disabled={blocked || !secret.text}>Test it</Button></footer>
        </Form>
      )}
    </Dialog>
  );
}
