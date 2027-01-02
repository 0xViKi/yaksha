import { getCurrentWindow } from "@tauri-apps/api/window";
import { Dices, Eye, EyeOff, RefreshCw, ShieldCheck, TimerReset } from "lucide-react";
import { useEffect, useState } from "react";

import type { Generated } from "../bindings/Generated";
import type { Group } from "../bindings/Group";
import type { WishView } from "../bindings/WishView";
import { Amount } from "../Amount";
import { call } from "../ipc";
import { Button, Form, IconButton, Segments, TextField, useAction } from "../ui";
import { type Kind, Kinds, Letters, Meter, quality } from "../vault/Generator";
import { Scene } from "./Scene";

/** Seconds that a password stays after the last press or key. */
const SECONDS = 10;
const KINDS: Kind[] = [["upper", "A-Z", "Capital letters"], ["lower", "a-z", "Small letters"], ["digits", "0-9", "Digits"], ["symbols", "#$%&", "Symbols"]];
const SIZES = { characters: { label: "Length", min: 8, max: 64 }, words: { label: "Words", min: 4, max: 12 } };

/**
 * The generator in a window of its own, for a browser. A password never goes to the clipboard: the only way out is
 * into the vault, and from there into the page.
 */
export function QuickGenerator({ wish }: { wish: WishView }) {
  const [title, setTitle] = useState("");
  const [username, setUsername] = useState(wish.username);
  const [mode, setMode] = useState<keyof typeof SIZES>("characters");
  const [sizes, setSizes] = useState({ characters: 20, words: 6 });
  const [groups, setGroups] = useState(KINDS.map(([group]) => group));
  const [made, setMade] = useState<Generated | null>(null);
  const [again, setAgain] = useState(0);
  /** Goes up with each press and key, which starts the seconds again. */
  const [beat, setBeat] = useState(0);
  const [left, setLeft] = useState(SECONDS);
  const [shown, setShown] = useState(true);
  const { run, errorMessage } = useAction();
  const saving = useAction();
  const size = sizes[mode];
  useEffect(() => void run(async () => {
    setMade(await call("generate", {
      options: mode === "characters"
        ? { mode, length: size, groups, own: "", never: "", look: false, every: true }
        : { mode, words: size, own: [], separator: "-", letters: "lower", number: false },
    }));
    setBeat((beat) => beat + 1);
  }), [mode, size, groups, again, run]);
  useEffect(() => {
    const ends = Date.now() + SECONDS * 1000;
    setLeft(SECONDS);
    const timer = setInterval(() => {
      const left = Math.ceil((ends - Date.now()) / 1000);
      setLeft(Math.max(0, left));
      if (left > 0) return;
      setMade(null);
      clearInterval(timer);
    }, 200);
    return () => clearInterval(timer);
  }, [beat]);
  useEffect(() => {
    const used = (event: Event) => {
      if (event instanceof KeyboardEvent && event.key === "Escape") void getCurrentWindow().close();
      setBeat((beat) => beat + 1);
    };
    window.addEventListener("pointerdown", used);
    window.addEventListener("keydown", used);
    return () => {
      window.removeEventListener("pointerdown", used);
      window.removeEventListener("keydown", used);
    };
  }, []);

  const another = () => setAgain(again + 1);
  const toggle = (group: Group) => setGroups(!groups.includes(group) ? [...groups, group] : groups.length > 1 ? groups.filter((other) => other !== group) : groups);
  return (
    <Scene title={wish.site ? `New password for ${wish.site}` : "New password"} icon={<Dices size={20} aria-hidden />} quick>
      <div className="out">
        {made
          ? <output aria-label="Generated" className={mode === "characters" && size <= 24 ? "" : "long"}>{shown ? <Letters text={made.text} plain={mode === "words"} /> : "•".repeat(Math.min(32, made.text.length))}</output>
          : <p className="cleared" role="status"><TimerReset size={20} aria-hidden />{`Cleared after ${SECONDS} seconds.`}</p>}
        <div className="out-acts">
          {made && <IconButton className="bare" icon={shown ? EyeOff : Eye} label={shown ? "Hide" : "Show"} onClick={() => setShown(!shown)} />}
          {made
            ? <IconButton key={again} className={`bare ${again ? "again" : ""}`} icon={RefreshCw} label="Make another" onClick={another} />
            : <Button icon={RefreshCw} onClick={another}>Make a new one</Button>}
        </div>
        <Meter bits={made?.bits ?? 0} />
        <div className="verdict">
          {made ? <span>Quality: <strong>{quality(made.bits)[0]}</strong>{`, ${made.bits} bits`}</span> : <span className="muted">Nothing is kept.</span>}
          {made && <span className="muted">{"Clears in "}<b>{`${left} s`}</b></span>}
        </div>
        {made && <i key={beat} className="fuse" aria-hidden />}
      </div>
      {errorMessage}
      <Segments label="Kind" hideLabel value={mode} options={[["characters", "Password"], ["words", "Passphrase"]]} onChange={setMode} />
      <Amount {...SIZES[mode]} value={size} onChange={(size) => setSizes({ ...sizes, [mode]: size })} />
      {mode === "characters" && <Kinds small kinds={KINDS} chosen={groups} toggle={toggle} />}
      <Form onSubmit={() => made && saving.run(() => call("make_login", { number: wish.number, title, username, password: made.text }))}>
        {!wish.site && <TextField label="Name" placeholder="such as Home router" value={title} onChange={(event) => setTitle(event.target.value)} />}
        <TextField label="Username" value={username} onChange={(event) => setUsername(event.target.value)} />
        {saving.errorMessage}
        <Button kind="primary" type="submit" busy={saving.busy} disabled={!made || (!wish.site && !title.trim())}>{wish.site ? "Save and fill" : "Save in the vault"}</Button>
      </Form>
      <p className="hint safe"><ShieldCheck size={17} aria-hidden />{wish.site ? "Saved in your vault first, then filled in the page. Never on the clipboard." : "It goes only into your vault. Never on the clipboard."}</p>
    </Scene>
  );
}
