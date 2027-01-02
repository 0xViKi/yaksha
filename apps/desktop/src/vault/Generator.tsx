import { Check as Tick, Copy, Eye, EyeOff, RefreshCw } from "lucide-react";
import { type CSSProperties, type KeyboardEvent, useEffect, useState } from "react";

import type { Generated } from "../bindings/Generated";
import type { GeneratorOptions } from "../bindings/GeneratorOptions";
import type { Group } from "../bindings/Group";
import type { LetterCase } from "../bindings/LetterCase";
import { Amount } from "../Amount";
import { call } from "../ipc";
import { Button, Check, IconButton, Message, Segments, TextField, useAction, useBurning, useCopy } from "../ui";
import { kindOf } from "./LargeType";

type Mode = GeneratorOptions["mode"];
/** A group, what stands on its button, and its name. */
export type Kind = [Group, string, string];
const MAIN: Kind[] = [["upper", "A-Z", "Capital letters"], ["lower", "a-z", "Small letters"], ["digits", "0-9", "Digits"]];
const SIMPLE: Kind[] = [...MAIN, ["symbols", "# $ % &", "Symbols"], ["latin", "¡ § © ñ", "Extended ASCII"]];
const FINE: Kind[] = [
  ...MAIN, ["logo", "# $ % & @ ^", "Signs"], ["math", "< * + ! ? =", "Maths"], ["punct", ". , : ;", "Punctuation"], ["quote", "\" '", "Quotes"],
  ["slash", "\\ / | _ -", "Dashes and slashes"], ["brace", "{ [ ( ) ] }", "Brackets"], ["latin", "¡ § © ñ", "Extended ASCII"],
  ["greek", "α β γ δ", "Greek"], ["currency", "€ £ ₹ ₿", "Currency"], ["space", "space", "Space"],
];
/** What most websites take is in these two. */
const SYMBOLS: Group[] = ["logo", "math"];
const RARE: Group[] = ["latin", "greek", "currency"];
const CASES: [LetterCase, string][] = [["lower", "lower"], ["upper", "UPPER"], ["title", "Title"], ["mixed", "mIxEd"]];
const MODES: [Mode, string][] = [["characters", "Password"], ["words", "Passphrase"], ["seed", "Seed phrase"]];
const SIZES: Record<Mode, { label: string; min: number; max: number; step: number; marks: number[] }> = {
  characters: { label: "Length", min: 4, max: 128, step: 1, marks: [4, 32, 64, 96, 128] },
  words: { label: "Words", min: 3, max: 20, step: 1, marks: [3, 8, 12, 16, 20] },
  seed: { label: "Words", min: 12, max: 24, step: 3, marks: [12, 15, 18, 21, 24] },
};
const START = {
  mode: "characters" as Mode, sizes: { characters: 20, words: 6, seed: 12 }, groups: ["upper", "lower", "digits", "symbols"] as Group[], fine: false,
  own: "", never: "", look: false, every: true, ownWords: "", separator: "-", letters: "lower" as LetterCase, number: false,
};
type Choices = typeof START;
/** The last choices. The page starts again when the vault locks, so they last until then. */
let kept = START;

function optionsOf({ mode, sizes, groups, own, never, look, every, ownWords, separator, letters, number }: Choices): GeneratorOptions {
  switch (mode) {
    case "characters":
      return { mode, length: sizes.characters, groups, own, never, look, every };
    case "words":
      return { mode, words: sizes.words, own: ownWords.split(/[\s,]+/).filter(Boolean), separator, letters, number };
    case "seed":
      return { mode, words: sizes.seed, letters };
  }
}

/** Buttons that stay pressed, one for each type of characters. Small ones only show the characters. */
export function Kinds({ kinds, small, chosen, toggle }: { kinds: Kind[]; small?: boolean; chosen: Group[]; toggle: (group: Group) => void }) {
  return (
    <div className={`kinds ${small ? "fine" : ""}`}>
      {kinds.map(([group, sign, name]) => (
        <button key={group} type="button" aria-pressed={chosen.includes(group)} title={small ? name : undefined} onClick={() => toggle(group)}>
          <small className={small ? "only-heard" : undefined}>{name}</small> <b>{sign}</b>
        </button>
      ))}
    </div>
  );
}

/** How good it is, in words and as a colour. */
export function quality(bits: number): [string, string] {
  return bits < 40 ? ["Poor", "poor"] : bits < 75 ? ["Weak", "weak"] : bits < 100 ? ["Good", "fine"] : ["Excellent", ""];
}

/** A scale with its steps where the words for the quality change. */
export function Meter({ bits }: { bits: number }) {
  return <div className={`meter ${quality(bits)[1]}`} aria-hidden><i style={{ transform: `scaleX(${Math.min(1, bits / 160)})` }} /></div>;
}

export function Generator({ use, name = "Use this" }: { use?: (text: string) => void; name?: string }) {
  const [now, setNow] = useState(kept);
  const [made, setMade] = useState<Generated | null>(null);
  const [again, setAgain] = useState(0);
  const [shown, setShown] = useState(true);
  const { run, errorMessage } = useAction();
  const copy = useCopy();
  const copied = useBurning() === "generated";
  const { mode, sizes, groups, fine, letters } = now;
  const size = sizes[mode];
  const set = (part: Partial<Choices>) => {
    kept = { ...now, ...part };
    setNow(kept);
  };
  useEffect(() => void run(async () => {
    setMade(null);
    setMade(await call("generate", { options: optionsOf(now) }));
  }), [now, again, run]);
  useEffect(() => {
    const key = (event: globalThis.KeyboardEvent) => {
      if (!(event.ctrlKey || event.metaKey) || event.shiftKey || event.altKey || event.key.toLowerCase() !== "r") return;
      event.preventDefault();
      setAgain((n) => n + 1);
    };
    window.addEventListener("keydown", key);
    return () => window.removeEventListener("keydown", key);
  }, []);

  const toggle = (group: Group) => set({ groups: groups.includes(group) ? groups.filter((other) => other !== group) : [...groups, group] });
  /** The simple view has fewer types, so what it can't show is left behind with the rest. */
  const advance = () => set(fine
    ? {
      fine: false, own: "", never: "",
      groups: SIMPLE.map(([group]) => group).filter((group) => (group === "symbols" ? SYMBOLS.some((part) => groups.includes(part)) : groups.includes(group))),
    }
    : { fine: true, groups: groups.flatMap((group) => (group === "symbols" ? SYMBOLS : [group])) });
  const turn = (event: KeyboardEvent<HTMLDivElement>) => {
    const by = { ArrowRight: 1, ArrowLeft: -1 }[event.key];
    if (!by) return;
    event.preventDefault();
    const at = (MODES.findIndex(([other]) => other === mode) + by + MODES.length) % MODES.length;
    set({ mode: MODES[at]![0], letters: "lower" });
    (event.currentTarget.children[at] as HTMLElement).focus();
  };
  const text = made?.text ?? "";
  const rare = mode === "characters" && (groups.some((group) => RARE.includes(group)) || /[^ -~]/.test(now.own));
  return (
    <div className={`generator ${use ? "small" : ""}`}>
      <div className="out">
        <output aria-label="Generated" className={mode === "characters" && size <= 44 ? "" : "long"}>
          {shown ? <Letters text={text} plain={mode !== "characters"} /> : "•".repeat(Math.min(40, text.length))}
        </output>
        <div className="out-acts">
          <IconButton className="bare" icon={shown ? EyeOff : Eye} label={shown ? "Hide" : "Show"} onClick={() => setShown(!shown)} />
          <IconButton key={again} className={`bare ${again ? "again" : ""}`} icon={RefreshCw} label="Make another" title="Make another (Ctrl+R)" onClick={() => setAgain(again + 1)} />
          <Button kind={use ? "plain" : "primary"} icon={copied ? Tick : Copy} disabled={!made}
            onClick={() => made && copy(MODES.find(([other]) => other === mode)![1], () => call("copy_text", { text: made.text }), "generated")}>{copied ? "Copied" : "Copy"}</Button>
        </div>
        <Meter bits={made?.bits ?? 0} />
        <div className="verdict">
          <span>Quality: <strong>{made && quality(made.bits)[0]}</strong></span>
          <span className="muted">{`${[...text].length} characters`}</span>
          <span>{`${made?.bits ?? 0} bits`}</span>
        </div>
      </div>
      {errorMessage}
      <div>
        <div className="tabs" role="tablist" aria-label="Kind" onKeyDown={turn}>
          {MODES.map(([tab, name]) => (
            <button key={tab} type="button" role="tab" aria-selected={tab === mode} aria-controls="generator-sheet" tabIndex={tab === mode ? 0 : -1}
              onClick={() => set({ mode: tab, letters: "lower" })}>{name}</button>
          ))}
        </div>
        <div className="tab-sheet" id="generator-sheet" role="tabpanel" aria-label={MODES.find(([other]) => other === mode)![1]} key={mode}>
          <Amount {...SIZES[mode]} value={size} onChange={(size) => set({ sizes: { ...sizes, [mode]: size } })}>
            {mode === "characters" && <button type="button" className="button" aria-pressed={fine} onClick={advance}>Advanced</button>}
          </Amount>
          {mode === "characters" && (
            <>
              <h2>Character types</h2>
              <Kinds kinds={fine ? FINE : SIMPLE} small={fine} chosen={groups} toggle={toggle} />
              {fine && (
                <>
                  <div className="two">
                    <TextField label="Also choose from" className="input secret" placeholder="any characters, such as ★" value={now.own} maxLength={100}
                      onChange={(event) => set({ own: event.target.value })} />
                    <div className="with-button">
                      <TextField label="Do not include" className="input secret" placeholder="any characters" value={now.never} maxLength={100}
                        onChange={(event) => set({ never: event.target.value })} />
                      <Button onClick={() => set({ groups: ["digits"], own: "ABCDEF", never: "", look: false, sizes: { ...sizes, characters: 32 } })}>Hex</Button>
                    </div>
                  </div>
                  <div className="two">
                    <Check label="Leave out look-alikes" hint="Such as 0 and O, or l and 1." checked={now.look} onChange={(look) => set({ look })} />
                    <Check label="Use every chosen type" hint="At least once each." checked={now.every} onChange={(every) => set({ every })} />
                  </div>
                </>
              )}
              {rare && <Message>Some websites refuse these characters, and they are hard to type on a phone.</Message>}
            </>
          )}
          {mode === "words" && (
            <div className="two">
              <TextField label="Your own words" placeholder="such as monsoon tiger" value={now.ownWords} hint="Up to 5. They help you remember, but add no strength."
                onChange={(event) => set({ ownWords: event.target.value })} />
              <TextField label="Between words" className="input secret" maxLength={3} value={now.separator} onChange={(event) => set({ separator: event.target.value })} />
            </div>
          )}
          {mode !== "characters" && <Segments label="Letter case" value={letters} options={CASES} onChange={(letters) => set({ letters })} />}
          {mode === "words" && <Check label="Add a digit to one word" checked={now.number} onChange={(number) => set({ number })} />}
          {mode === "seed" && (letters === "lower"
            ? <p className="muted">A standard seed phrase (BIP-39), from a fixed list of 2,048 words.</p>
            : <Message>Crypto wallets expect lower case. In this case, use the phrase only as a password.</Message>)}
        </div>
      </div>
      {use && <footer><Button kind="primary" disabled={!made} onClick={() => made && use(made.text)}>{name}</Button></footer>}
    </div>
  );
}

/** Digits and symbols in their own colours. They come in from left to right. */
export function Letters({ text, plain }: { text: string; plain?: boolean }) {
  if (plain) return text;
  return [...text].map((letter, i) => <span key={i} className={kindOf(letter).kind} style={{ "--i": Math.min(i, 30) } as CSSProperties}>{letter}</span>);
}
