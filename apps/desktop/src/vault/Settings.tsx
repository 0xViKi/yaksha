import { Clipboard, FileLock2, HardDrive, History, Info, KeyRound, Keyboard, Lock, type LucideIcon, Palette } from "lucide-react";
import { useCallback, useEffect, useState } from "react";

import type { Accent } from "../bindings/Accent";
import type { BackupView } from "../bindings/BackupView";
import type { Preferences } from "../bindings/Preferences";
import type { Report } from "../bindings/Report";
import type { Status } from "../bindings/Status";
import { count, day, duration, moment, size } from "../format";
import { asError, call, changePreferences } from "../ipc";
import { AFTER_LOCK } from "../locked/Locked";
import { NewPassword, problemWith } from "../locked/NewPassword";
import { SecretEntry, type SecretValue } from "../locked/SecretEntry";
import { Button, Check, Confirm, Dialog, Form, Message, Panel, PasswordField, Segments, Select, useAction, useToast } from "../ui";

export type Section = "look" | "locking" | "copying" | "vault" | "backups" | "password" | "versions" | "keys" | "about";
type Props = { status: Status; refresh: () => Promise<void>; update: (part: Partial<Preferences>) => void };

const SECTIONS: Record<Section, { name: string; icon: LucideIcon; show: (props: Props) => React.ReactNode }> = {
  look: { name: "Look", icon: Palette, show: Look },
  locking: { name: "Locking", icon: Lock, show: Locking },
  copying: { name: "Copying and privacy", icon: Clipboard, show: Copying },
  vault: { name: "Vault file", icon: FileLock2, show: VaultFile },
  backups: { name: "Backups", icon: HardDrive, show: Backups },
  password: { name: "Password and recovery", icon: KeyRound, show: Password },
  versions: { name: "Older versions", icon: History, show: Versions },
  keys: { name: "Keys", icon: Keyboard, show: Keys },
  about: { name: "About", icon: Info, show: About },
};

const times = (seconds: number[]): [number, string][] => seconds.map((s) => [s, duration(s)]);

export function Settings(
  { status, refresh, section, setSection }: {
    status: Status;
    refresh: () => Promise<void>;
    section: Section;
    setSection: (section: Section) => void;
  },
) {
  const toast = useToast();
  const update = useCallback(async (part: Partial<Preferences>) => {
    try {
      await changePreferences(part);
      await refresh();
    } catch (error) {
      toast(asError(error).message);
    }
  }, [refresh, toast]);
  const Show = SECTIONS[section].show;
  return (
    <div className="settings">
      <Panel as="nav" className="sections" aria-label="Settings">
        <ul>
          {(Object.keys(SECTIONS) as Section[]).map((key) => {
            const { name, icon: Icon } = SECTIONS[key];
            return (
              <li key={key}>
                <button type="button" className="nav-link" aria-current={key === section ? "page" : undefined} onClick={() => setSection(key)}>
                  <Icon size={20} aria-hidden /><span className="name">{name}</span>
                </button>
              </li>
            );
          })}
        </ul>
      </Panel>
      <Panel as="main" className="detail" inside="setting" aria-label={SECTIONS[section].name}>
        <h1>{SECTIONS[section].name}</h1>
        <Show status={status} refresh={refresh} update={update} />
      </Panel>
    </div>
  );
}

function Locking({ status: { preferences }, update }: Props) {
  return (
    <>
      <Select label="Lock when nobody uses the vault for" value={preferences.lock_after ?? 0}
        options={[...times([30, 60, 120, 300, 600, 900, 1800, 3600]), [0, "Never"]]}
        onChange={(seconds) => update({ lock_after: seconds || null })} />
      {preferences.lock_after === null && <Message>Anyone who uses this computer while you are away can read your vault.</Message>}
      <Check label="Lock when the window is minimised" checked={preferences.lock_on_minimise}
        onChange={(lock_on_minimise) => update({ lock_on_minimise })} />
      <p className="quiet">The vault always locks when the computer sleeps, its screen locks or Yaksha closes. Press Ctrl+L to lock it at once.</p>
    </>
  );
}

function Copying({ status: { preferences }, update }: Props) {
  return (
    <>
      <Select label="Clear copied text after" value={preferences.clear_clipboard_after ?? 0}
        options={[...times([10, 20, 30, 60, 120]), [0, "Only when the vault locks"]]}
        hint="Other programs can read the clipboard before it is cleared. Some clipboard managers keep a copy."
        onChange={(seconds) => update({ clear_clipboard_after: seconds || null })} />
      <Select label="Hide shown passwords after" value={preferences.hide_secrets_after} options={times([10, 30, 60, 120])}
        onChange={(hide_secrets_after) => update({ hide_secrets_after })} />
      <Check label="Hide Yaksha from screenshots and screen sharing" hint="Works on Windows and macOS. Linux has no such control."
        checked={preferences.block_screenshots} onChange={(block_screenshots) => update({ block_screenshots })} />
    </>
  );
}

const ACCENTS: [Accent, string][] = [
  ["violet", "Violet"], ["cyan", "Cyan"], ["lime", "Lime"], ["plasma", "Plasma"], ["magenta", "Magenta"], ["solar", "Solar"], ["ember", "Ember"],
];

function Look({ status: { preferences }, update }: Props) {
  return (
    <>
      <Segments label="Theme" value={preferences.theme} options={[["system", "Same as the computer"], ["dark", "Dark"], ["light", "Light"]]}
        hint="The lock screen is always dark." onChange={(theme) => update({ theme })} />
      <fieldset className="swatches">
        <legend>Colour</legend>
        <div>
          {ACCENTS.map(([accent, name]) => (
            <label key={accent} data-accent={accent}>
              <input type="radio" name="accent" checked={preferences.accent === accent} onChange={() => update({ accent })} />
              <i aria-hidden />{name}
            </label>
          ))}
        </div>
      </fieldset>
      <Segments label="Vault layout" value={preferences.layout} onChange={(layout) => update({ layout })}
        options={[["hub", "Hub"], ["tiles", "Tiles"], ["focus", "Focus"], ["table", "Table"]]}
        hint={{
          hub: "Opens on favourites, recent items, health and backups.",
          tiles: "Every item is a tile with its copy buttons.",
          focus: "A slim list and one large item.",
          table: "Rows you can sort, with the item below.",
        }[preferences.layout]} />
      <Segments label="Panels" value={preferences.panels} onChange={(panels) => update({ panels })}
        options={[["notch", "Notch"], ["neon", "Neon"], ["frame", "Frame"]]} />
      <Segments label="Buttons" value={preferences.buttons} onChange={(buttons) => update({ buttons })}
        options={[["edge", "Light edge"], ["soft", "Soft"], ["capsule", "Capsule"], ["slant", "Slant"]]} />
      <Segments label="Logo" value={preferences.logo} onChange={(logo) => update({ logo })} options={[["outline", "Outline"], ["filled", "Filled"]]} />
      <Segments label="Motion" value={preferences.less_motion ? "calm" : "lively"} options={[["lively", "Lively"], ["calm", "Calm"]]}
        hint="It is always calm when your computer asks for less motion." onChange={(motion) => update({ less_motion: motion === "calm" })} />
      <Check label="Dim the other panels" hint="They step back while the pointer is on one." checked={preferences.dimming}
        onChange={(dimming) => update({ dimming })} />
      <Select label="Text size" value={preferences.text_size}
        options={[90, 100, 110, 125, 150].map((percent) => [percent, `${percent}%`])}
        onChange={(text_size) => update({ text_size })} />
      <Check label="Solid panels" hint="Nothing behind the window shows through. Easier to read, and lighter work for an older computer."
        checked={preferences.solid_panels} onChange={(solid_panels) => update({ solid_panels })} />
      <Check label="Use a normal window" checked={preferences.normal_window}
        hint="With your computer's own frame. Choose it if the corners around the lock screen are black. Turning it off again takes effect the next time Yaksha starts."
        onChange={(normal_window) => update({ normal_window })} />
    </>
  );
}

const KEYS: [string, string][] = [
  ["Ctrl+K", "Find an item or do anything"], ["Ctrl+F", "Filter the list"], ["↑ ↓", "Move through the list"], ["Ctrl+C", "Copy the password, if no text is selected"],
  ["Ctrl+B", "Copy the username"], ["Ctrl+U", "Open the website"], ["Ctrl+Shift+U", "Copy the website"], ["Ctrl+N", "New item"],
  ["Ctrl+G", "Password generator"], ["Ctrl+,", "Settings"], ["Esc", "Close the item"], ["Ctrl+L", "Lock at once"],
];

function Keys() {
  return (
    <dl className="keys">
      {KEYS.map(([keys, action]) => <div key={keys}><dt><kbd>{keys}</kbd></dt><dd>{action}</dd></div>)}
    </dl>
  );
}

function Backups({ status, refresh, update }: Props) {
  const [backups, setBackups] = useState<BackupView[] | null>(null);
  const [all, setAll] = useState(false);
  const [testing, setTesting] = useState<BackupView | null>(null);
  const [restoring, setRestoring] = useState(false);
  const { run, busy, errorMessage } = useAction();
  const list = useAction();
  const toast = useToast();
  const { backup, preferences } = status;
  const load = list.run;
  useEffect(() => void load(async () => setBackups(await call("backups"))), [backup, load]);
  const shown = (all ? backups : backups?.slice(0, 8)) ?? [];
  return (
    <>
      {backup.problem && <Message>{backup.problem}</Message>}
      <Check label="Back up by itself" hint="Every 15 minutes while the vault is open, if something changed." checked={preferences.automatic_backups}
        onChange={(automatic_backups) => update({ automatic_backups })} />
      <div>
        <h2>Folder</h2>
        <p className="path">{backup.folder}</p>
        {backup.same_disk && <Message>These backups are on the same disk as your vault. If the disk breaks, you lose both. Choose a folder on another drive.</Message>}
        <div className="actions">
          <Button kind={backup.same_disk ? "primary" : "plain"} onClick={() => run(async () => {
            if (await call("pick_backup_folder")) await refresh();
          })}>Choose a folder</Button>
          {!backup.own_folder && <Button onClick={() => run(async () => {
            await call("use_own_backup_folder");
            await refresh();
          })}>Use Yaksha's own folder</Button>}
          <Button onClick={() => run(() => call("show_files", { backups: true }))}>Show the folder</Button>
        </div>
      </div>
      {errorMessage}
      <div>
        <h2>Your backups</h2>
        {list.errorMessage}
        <ul className="backups">
          {shown.map((backup) => (
            <li key={backup.file} className="inner">
              <span><strong>{moment(backup.made)}</strong> {size(backup.bytes)}{backup.kind === "manual" && ", made by you"}</span>
              <Button aria-label={`Test the backup of ${moment(backup.made)}`} onClick={() => setTesting(backup)}>Test</Button>
            </li>
          ))}
        </ul>
        {backups?.length === 0 && <p className="quiet">None yet.</p>}
        {backups && backups.length > shown.length && <Button kind="link" onClick={() => setAll(true)}>Show all {backups.length}</Button>}
        <div className="actions">
          <Button busy={busy} onClick={() => run(async () => {
            const report = await call("backup_now");
            toast(`Backed up and checked: ${count(report.items, "item")}.`);
            await refresh();
          })}>Back up now</Button>
          <Button onClick={() => setRestoring(true)}>Restore a backup</Button>
        </div>
      </div>
      <p className="quiet">
        A backup opens with the master password or recovery key the vault had at that time. Automatic ones are thinned out: all from the
        last day, then daily for a month, weekly for 12 weeks and monthly for a year. Yours are never removed.
      </p>
      {testing && <TestBackup backup={testing} onClose={() => setTesting(null)} />}
      {restoring && (
        <Confirm title="Restore a backup?" yes="Lock and continue"
          text="Yaksha locks the vault first. The backup becomes a new vault, and this one stays as it is."
          action={async () => {
            sessionStorage.setItem(AFTER_LOCK, "restore");
            await call("lock");
          }} onClose={() => setRestoring(false)} />
      )}
    </>
  );
}

function TestBackup({ backup, onClose }: { backup: BackupView; onClose: () => void }) {
  const [secret, setSecret] = useState<SecretValue>({ text: "", recoveryKey: false });
  const [report, setReport] = useState<Report | null>(null);
  const { run, busy, blocked, errorMessage } = useAction();
  return (
    <Dialog title="Test this backup" onClose={onClose}>
      {report ? (
        <>
          <Message kind="info">
            <strong>This backup works.</strong> It holds {count(report.items, "item")}
            {report.last_modified !== null && <>, last changed on {day(report.last_modified)}</>}.
          </Message>
          <footer><Button kind="primary" onClick={onClose}>Done</Button></footer>
        </>
      ) : (
        <Form onSubmit={() => run(async () => setReport(await call("test_backup", {
          source: { kind: "listed", value: backup.file }, secret: secret.text, recoveryKey: secret.recoveryKey,
        })))}>
          <p>Yaksha restores the backup of {moment(backup.made)} to a temporary file, checks it, and removes the file again.</p>
          <SecretEntry value={secret} onChange={setSecret} />
          {errorMessage}
          <footer><Button kind="primary" type="submit" busy={busy} disabled={blocked || !secret.text}>Test it</Button></footer>
        </Form>
      )}
    </Dialog>
  );
}

function Password({ refresh }: Props) {
  const [current, setCurrent] = useState("");
  const [value, setValue] = useState({ password: "", again: "" });
  const [known, setKnown] = useState<"no" | "yes" | null>(null);
  const { run, busy, blocked, errorMessage } = useAction();
  const toast = useToast();
  return (
    <Form onSubmit={() => run(async () => {
      const confirm = await call("change_password", { current, new: value.password, mayBeKnown: known === "yes" });
      setCurrent("");
      setValue({ password: "", again: "" });
      if (!confirm) toast("Your master password is changed.");
      await refresh();
    })}>
      <p>Change the master password here. This is also how you get a new recovery key.</p>
      <PasswordField label="Current master password" value={current} onChange={(event) => setCurrent(event.target.value)} />
      <NewPassword value={value} onChange={setValue} />
      <fieldset className="choices">
        <legend>Could someone else know your current password or recovery key?</legend>
        <label><input type="radio" name="known" checked={known === "no"} onChange={() => setKnown("no")} />No. Keep my recovery key.</label>
        <label><input type="radio" name="known" checked={known === "yes"} onChange={() => setKnown("yes")} />Yes, or not sure. Replace my recovery key too.</label>
      </fieldset>
      {known === "yes" && (
        <Message>
          Someone who already opened your vault has seen what was in it. Change those passwords on their websites too. Older backups still
          open with the old password.
        </Message>
      )}
      {errorMessage}
      <div className="actions">
        <Button kind="primary" type="submit" busy={busy} disabled={blocked || !current || !known || !!problemWith(value)}>
          {known === "yes" ? "Next: new recovery key" : "Change password"}
        </Button>
      </div>
    </Form>
  );
}

function Versions({ status, refresh }: Props) {
  const [asking, setAsking] = useState<number | null>(null);
  const now = status.history_limit ?? 0;
  const toast = useToast();
  const set = async (limit: number) => {
    await call("set_history_limit", { limit: limit || null });
    await refresh();
  };
  return (
    <>
      <Select label="Versions to keep of each item" value={now}
        options={[[10, "10"], [25, "25"], [50, "50"], [100, "100"], [0, "All"]]}
        hint="Every time you save an item, the version before it is kept."
        onChange={(limit) => {
          const fewer = limit !== 0 && (now === 0 || limit < now);
          if (fewer) setAsking(limit);
          else void set(limit).catch((error) => toast(asError(error).message));
        }} />
      {asking !== null && (
        <Confirm title={`Keep only ${asking} versions?`} text="Older versions of every item beyond that are removed now. This cannot be undone."
          yes="Remove older versions" danger action={() => set(asking)} onClose={() => setAsking(null)} />
      )}
    </>
  );
}

function VaultFile({ status, refresh }: Props) {
  const vault = status.vaults[status.current];
  const { run, busy, errorMessage } = useAction();
  const [old, setOld] = useState<string | null>(null);
  const toast = useToast();
  return (
    <>
      <p>This is the file that you open every day. It holds everything, encrypted.</p>
      <p className="path">{vault?.location}</p>
      {errorMessage}
      <div className="actions">
        <Button busy={busy} onClick={() => run(async () => {
          if (!(await call("move_vault"))) return;
          setOld(vault?.location ?? "");
          toast("Moved. Yaksha now uses the new file.");
          await refresh();
        })}>Move it to another folder</Button>
        <Button onClick={() => run(() => call("show_files", { backups: false }))}>Show the file</Button>
      </div>
      <p className="quiet">Yaksha copies the vault, checks the copy, and only then uses it. A folder that syncs to the internet is risky: if two computers change the vault at once, one can overwrite the other.</p>
      {old !== null && (
        <Confirm title="Remove the old file?" yes="Remove the old file" danger
          text={<>The vault is now in its new folder. The old file is still at <span className="path">{old}</span>. It opens with the same password, but no longer changes.</>}
          action={async () => {
            await call("remove_moved_file");
            toast("The old file is removed.");
          }} onClose={() => setOld(null)} />
      )}
    </>
  );
}

function About(_: Props) {
  return (
    <>
      <Message>Yaksha is a test build. No independent expert has checked it. Use made-up passwords only.</Message>
      <p>Yaksha works without the internet and makes no connections. Websites open in your own browser.</p>
      <p className="quiet">
        Open source under Apache 2.0. Passphrase words by the Electronic Frontier Foundation, CC BY 3.0 US. Seed phrase words from BIP-39, MIT. Chakra Petch, Inter and JetBrains
        Mono under the SIL Open Font License.
      </p>
    </>
  );
}
