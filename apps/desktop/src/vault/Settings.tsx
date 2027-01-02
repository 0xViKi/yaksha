import { AppWindow, CircleDashed, Clipboard, Dices, FileLock2, History, Info, KeyRound, Keyboard, Lock, type LucideIcon, Palette, RefreshCw, SlidersHorizontal } from "lucide-react";
import { useCallback, useState } from "react";

import type { Accent } from "../bindings/Accent";
import type { Preferences } from "../bindings/Preferences";
import type { Status } from "../bindings/Status";
import { duration } from "../format";
import { asError, call, changePreferences } from "../ipc";
import { NewPassword, problemWith } from "../locked/NewPassword";
import { Button, Check, Confirm, Form, Message, Panel, PasswordField, Segments, Select, TextField, useAction, useToast } from "../ui";
import { Plate } from "../motion";
import { PRODUCT } from "../product";
import { Browsers } from "./Browsers";
import { Generator } from "./Generator";

export type Section = "generator" | "general" | "sync" | "look" | "locking" | "copying" | "browsers" | "vault" | "password" | "versions" | "keys" | "about";
type Props = { status: Status; refresh: () => Promise<void>; update: (part: Partial<Preferences>) => void };

const SECTIONS: Record<Section, { name: string; icon: LucideIcon; show: (props: Props) => React.ReactNode }> = {
  general: { name: "General", icon: SlidersHorizontal, show: General },
  look: { name: "Appearance", icon: Palette, show: Look },
  locking: { name: "Security", icon: Lock, show: Locking },
  password: { name: "Authentication", icon: KeyRound, show: Authentication },
  vault: { name: "Vault", icon: FileLock2, show: VaultFile },
  generator: { name: "Password generator", icon: Dices, show: GeneratorSettings },
  keys: { name: "Search and shortcuts", icon: Keyboard, show: Keys },
  browsers: { name: "Browsers", icon: AppWindow, show: Browsers },
  sync: { name: "Sync", icon: RefreshCw, show: Sync },
  copying: { name: "Privacy", icon: Clipboard, show: Copying },
  versions: { name: "Advanced", icon: History, show: Versions },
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
                  {key === section && <Plate group="sections" />}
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
      <Select label="Keep the vault open" value={preferences.lock_after ?? 0}
        options={[[0, "Until the screen sleeps or locks"], ...times([30, 60, 120, 300, 600, 900, 1800, 3600]).map(([seconds, time]): [number, string] => [seconds, `Until nobody uses it for ${time}`])]}
        onChange={(seconds) => update({ lock_after: seconds || null })} />
      {preferences.lock_after === null && <Message>Until then, anyone who uses this computer while you are away can read your vault. Check that your screen turns off by itself.</Message>}
      <Check label="Lock when the window is minimised" checked={preferences.lock_on_minimise}
        onChange={(lock_on_minimise) => update({ lock_on_minimise })} />
      {preferences.keep_running && (
        <Check label="Lock when the window closes" checked={preferences.lock_on_close} onChange={(lock_on_close) => update({ lock_on_close })} />
      )}
      <p className="quiet">The vault always locks when the computer sleeps, its screen locks or you quit Yaksha. Press Ctrl+L to lock it at once.</p>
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

const ACCENTS: [Accent, string, string][] = [
  ["fusion", "Cyber Fusion", "Cyan and violet"], ["synth", "Neon Synth", "Violet and magenta"], ["arctic", "Arctic", "Ice blue and cyan"],
  ["matrix", "Matrix", "Emerald and lime"], ["ember", "Ember", "Amber and crimson"],
];

function Look({ status: { preferences }, update }: Props) {
  return (
    <>
      <Segments label="Theme" value={preferences.theme}
        options={[["system", "System"], ["dark", "Dark"], ["light", "Light"], ["scheduled", "Scheduled"]]}
        hint={preferences.theme === "scheduled" ? "Light between these two times, dark otherwise." : "The unlock window is always dark."} onChange={(theme) => update({ theme })} />
      {preferences.theme === "scheduled" && (
        <div className="two times">
          <TextField type="time" label="Light from" value={preferences.light_from} onChange={(event) => event.target.value && update({ light_from: event.target.value })} />
          <TextField type="time" label="Dark from" value={preferences.light_to} onChange={(event) => event.target.value && update({ light_to: event.target.value })} />
        </div>
      )}
      <fieldset className="accents">
        <legend>Accent colours</legend>
        <div>
          {ACCENTS.map(([accent, name, colours]) => (
            <label key={accent} data-accent={accent}>
              <input type="radio" name="accent" checked={preferences.accent === accent} onChange={() => update({ accent })} />
              <i aria-hidden /><span><b>{name}</b><small>{colours}</small></span>
            </label>
          ))}
        </div>
        <p className="hint">Green, amber and red for good, warning and critical stay the same in all five.</p>
      </fieldset>
      <Segments label="Density" value={preferences.density} options={[["compact", "Compact"], ["comfortable", "Comfortable"], ["spacious", "Spacious"]]}
        hint="Changes rows, tables, widgets, forms and the side bar together." onChange={(density) => update({ density })} />
      <Select label="Text size" value={preferences.text_size} options={[90, 100, 110, 125, 150].map((percent) => [percent, `${percent}%`])}
        onChange={(text_size) => update({ text_size })} />
      <Check label="Reduce motion" hint="Always on when your computer asks for less motion." checked={preferences.less_motion}
        onChange={(less_motion) => update({ less_motion })} />
      <Check label="Solid surfaces" hint="No transparency anywhere, also around the unlock window." checked={preferences.solid_panels}
        onChange={(solid_panels) => update({ solid_panels })} />
    </>
  );
}

function General({ status: { preferences }, update }: Props) {
  return (
    <>
      <Check label="Keep running when the window closes" checked={preferences.keep_running}
        hint={`${PRODUCT} stays in the tray, near the clock. Some Linux desktops show no tray.`}
        onChange={(keep_running) => update({ keep_running })} />
      <Check label="Use a normal window" checked={preferences.normal_window}
        hint="With your computer's own frame. Choose it if the corners around the unlock window are black."
        onChange={(normal_window) => update({ normal_window })} />
    </>
  );
}

/** Says plainly what is not there. Nothing to press that does nothing. */
function Missing({ name, children }: { name: string; children: React.ReactNode }) {
  return (
    <div className="missing">
      <CircleDashed size={20} aria-hidden />
      <div><strong>{name}</strong><p className="muted">{children}</p></div>
      <span className="tag">Not available yet</span>
    </div>
  );
}

function Authentication(props: Props) {
  return (
    <>
      <Password {...props} />
      <h2>Other ways to unlock</h2>
      <Missing name="PIN">The vault has no secure store for a PIN yet.</Missing>
      <Missing name="Fingerprint or face">This needs your computer's own secure store, which the vault doesn't use yet.</Missing>
    </>
  );
}

function Sync() {
  return <Missing name="Sync between devices">Your vault stays on this computer. Syncing through your own server is planned.</Missing>;
}

const KEYS: [string, string][] = [
  ["Ctrl+K", "Find an item or do anything"], ["Ctrl+F", "Filter the list"], ["↑ ↓", "Move through the list"], ["Ctrl+C", "Copy the password, if no text is selected"],
  ["Ctrl+B", "Copy the username"], ["Ctrl+T", "Copy the one-time code"], ["Ctrl+U", "Open the website"], ["Ctrl+Shift+U", "Copy the website"], ["Ctrl+N", "New item"],
  ["Ctrl+G", "Password generator"], ["Ctrl+,", "Settings"], ["Esc", "Close the item"], ["Ctrl+L", "Lock at once"], ["Ctrl+Q", "Quit Yaksha"],
];

function GeneratorSettings() {
  return (
    <>
      <p>The generator keeps your last choices until the vault locks. What you choose here counts on its own page, too.</p>
      <Generator />
    </>
  );
}

function Keys() {
  return (
    <dl className="keys">
      {KEYS.map(([keys, action]) => <div key={keys}><dt><kbd>{keys}</kbd></dt><dd>{action}</dd></div>)}
    </dl>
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
          Whoever opened your vault has seen what was in it, so change those passwords on their websites too. Yaksha also locks your
          backups again, and those on other drives when you connect them. Copies that someone took still open with the old password.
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
        <Button onClick={() => run(() => call("show_vault"))}>Show the file</Button>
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
        Open source under Apache 2.0. Passphrase words by the Electronic Frontier Foundation, CC BY 3.0 US. Seed phrase words from BIP-39, MIT. Space Grotesk, Inter and JetBrains
        Mono under the SIL Open Font License.
      </p>
    </>
  );
}
