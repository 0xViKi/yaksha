import { Copy, RefreshCw } from "lucide-react";
import { useEffect, useState } from "react";

import type { Generated } from "../bindings/Generated";
import type { GeneratorOptions } from "../bindings/GeneratorOptions";
import type { Group } from "../bindings/Group";
import type { LetterCase } from "../bindings/LetterCase";
import { Amount } from "../Amount";
import { call } from "../ipc";
import { Button, Check, IconButton, Message, Segments, StrengthMeter, TextField, useAction, useCopy } from "../ui";
import { kindOf } from "./LargeType";

type Options = { [Mode in GeneratorOptions["mode"]]: Extract<GeneratorOptions, { mode: Mode }> };
type Mode = keyof Options;

const GROUPS: [Group, string, string][] = [
  ["lower", "a to z", ""],
  ["upper", "A to Z", ""],
  ["digits", "0 to 9", ""],
  ["symbols", "Symbols", "!#$%&*+"],
  ["marks", "Brackets and marks", "()[]{}<"],
  ["latin", "Extended ASCII", "¡§©±ÀÉñ"],
  ["greek", "Greek", "αβγδεζη"],
  ["currency", "Currency", "€£¥₹₩₿"],
  ["space", "Space", ""],
];
const RARE: Group[] = ["latin", "greek", "currency"];
const CASES: [LetterCase, string][] = [["lower", "lower"], ["upper", "UPPER"], ["title", "Title"], ["mixed", "mIxEd"]];
const NAMES: Record<Mode, string> = { characters: "Password", words: "Passphrase", seed: "Seed phrase" };

/** The last choices. The page starts again when the vault locks, so they last until then. */
let kept: { mode: Mode; options: Options } = {
  mode: "characters",
  options: {
    characters: { mode: "characters", length: 20, groups: ["lower", "upper", "digits", "symbols"], own: "", never: "" },
    words: { mode: "words", words: 5, own: [], separator: "-", letters: "lower", number: false },
    seed: { mode: "seed", words: 12, letters: "lower" },
  },
};

export function Generator({ use, name = "Use this", busy }: { use?: (text: string) => void; name?: string; busy?: boolean }) {
  const [mode, setMode] = useState(kept.mode);
  const [options, setOptions] = useState(kept.options);
  const [ownWords, setOwnWords] = useState(() => kept.options.words.own.join(" "));
  const [made, setMade] = useState<Generated | null>(null);
  const [again, setAgain] = useState(0);
  const { run, errorMessage } = useAction();
  const copy = useCopy();
  const { characters, words, seed } = options;
  const wanted = options[mode];
  useEffect(() => void run(async () => {
    setMade(null);
    setMade(await call("generate", { options: wanted }));
  }), [wanted, again, run]);

  const change = (next: Options) => {
    kept = { mode, options: next };
    setOptions(next);
  };
  const setCharacters = (part: Partial<Options["characters"]>) => change({ ...options, characters: { ...characters, ...part } });
  const setWords = (part: Partial<Options["words"]>) => change({ ...options, words: { ...words, ...part } });
  const rare = characters.groups.some((group) => RARE.includes(group)) || /[^ -~]/.test(characters.own);
  return (
    <div className="generator">
      <Segments label="Kind" hideLabel value={mode} options={[["characters", "Characters"], ["words", "Words"], ["seed", "Seed phrase"]]}
        onChange={(next) => {
          kept = { mode: next, options };
          setMode(next);
        }} />
      <div className="inner made">
        <output aria-label="Generated" className={mode}>{made && <Coloured text={made.text} plain={mode !== "characters"} />}</output>
        <IconButton icon={RefreshCw} label="Make another" onClick={() => setAgain(again + 1)} />
        <IconButton icon={Copy} label="Copy" disabled={!made}
          onClick={() => made && copy(NAMES[mode], () => call("copy_text", { text: made.text }))} />
      </div>
      {errorMessage ?? (made
        ? <div className="made-strength"><StrengthMeter strength={made.strength} /><span className="muted">{`${made.bits} bits`}</span></div>
        : <div className="strength">&nbsp;</div>)}
      {mode === "characters" && (
        <>
          <Amount label="How many characters" min={8} max={128} value={characters.length} onChange={(length) => setCharacters({ length })} />
          <fieldset className="chips">
            <legend>Use</legend>
            {GROUPS.map(([group, name, some]) => (
              <label key={group}>
                <input type="checkbox" checked={characters.groups.includes(group)} onChange={(event) => setCharacters({
                  groups: event.target.checked ? [...characters.groups, group] : characters.groups.filter((other) => other !== group),
                })} />
                <span>{name}{some && <small aria-hidden>{some}</small>}</span>
              </label>
            ))}
          </fieldset>
          <div className="two">
            <TextField label="Also use these" className="input secret" placeholder="any, such as §ñ★" value={characters.own} maxLength={100}
              onChange={(event) => setCharacters({ own: event.target.value })} />
            <TextField label="Never use these" className="input secret" placeholder="such as 0O1lI" value={characters.never} maxLength={100}
              onChange={(event) => setCharacters({ never: event.target.value })} />
          </div>
          {rare && <Message>Some websites refuse these characters, and they are hard to type on a phone.</Message>}
        </>
      )}
      {mode === "words" && (
        <>
          <Amount label="How many random words" min={4} max={20} value={words.words} onChange={(count) => setWords({ words: count })} />
          <div className="two">
            <TextField label="Your own words" placeholder="such as monsoon tiger" value={ownWords} hint="Up to 5. They help you remember, but add no strength."
              onChange={(event) => {
                setOwnWords(event.target.value);
                setWords({ own: event.target.value.split(/[\s,]+/).filter(Boolean) });
              }} />
            <TextField label="Between words" className="input secret" maxLength={3} value={words.separator}
              hint={words.separator ? "Up to 3 characters." : "Nothing, so the words run together."}
              onChange={(event) => setWords({ separator: event.target.value })} />
          </div>
          <Segments label="Letter case" value={words.letters} options={CASES} onChange={(letters) => setWords({ letters })} />
          <Check label="Add a number to one word" checked={words.number} onChange={(number) => setWords({ number })} />
        </>
      )}
      {mode === "seed" && (
        <>
          <Amount label="How many words" min={12} max={24} step={3} value={seed.words}
            onChange={(words) => change({ ...options, seed: { ...seed, words } })} />
          <Segments label="Letter case" value={seed.letters} options={CASES}
            onChange={(letters) => change({ ...options, seed: { ...seed, letters } })} />
          {seed.letters === "lower"
            ? <p className="muted">These are standard seed phrases (BIP-39), from a fixed list of 2,048 words.</p>
            : <Message>Crypto wallets expect lower case. In this case, use the phrase only as a password.</Message>}
        </>
      )}
      {use && (
        <footer><Button kind="primary" disabled={!made} busy={busy} onClick={() => made && use(made.text)}>{name}</Button></footer>
      )}
    </div>
  );
}

/** Digits and symbols in their own colours, so that l and 1 are easier to tell apart. */
export function Coloured({ text, plain }: { text: string; plain: boolean }) {
  if (plain) return text;
  const parts: { kind: string; text: string }[] = [];
  for (const character of text) {
    const { kind } = kindOf(character);
    const last = parts.at(-1);
    if (last?.kind === kind) last.text += character;
    else parts.push({ kind, text: character });
  }
  return parts.map((part, i) => <span key={i} className={part.kind}>{part.text}</span>);
}
