import { Copy, RefreshCw } from "lucide-react";
import { useEffect, useId, useState } from "react";

import type { Generated } from "../bindings/Generated";
import type { GeneratorOptions } from "../bindings/GeneratorOptions";
import { call } from "../ipc";
import { Button, Check, Field, IconButton, Select, StrengthMeter, useAction, useCopy } from "../ui";

type Password = Extract<GeneratorOptions, { mode: "password" }>;
type Passphrase = Extract<GeneratorOptions, { mode: "passphrase" }>;

export function Generator({ use }: { use?: (text: string) => void }) {
  const [mode, setMode] = useState<"password" | "passphrase">("password");
  const [password, setPassword] = useState<Password>({
    mode: "password", length: 20, lower: true, upper: true, digits: true, symbols: true, avoid_lookalikes: false,
  });
  const [phrase, setPhrase] = useState<Passphrase>({
    mode: "passphrase", words: 5, separator: "-", capitals: false, number: false,
  });
  const [made, setMade] = useState<Generated | null>(null);
  const [again, setAgain] = useState(0);
  const { run, errorMessage } = useAction();
  const copy = useCopy();
  const options = mode === "password" ? password : phrase;
  useEffect(() => void run(async () => {
    setMade(null);
    setMade(await call("generate", { options }));
  }), [options, again, run]);

  const kind = (key: "lower" | "upper" | "digits" | "symbols", label: string) => (
    <Check label={label} checked={password[key]} onChange={(on) => setPassword({ ...password, [key]: on })} />
  );
  return (
    <div className="generator">
      <div className="inner made">
        <output aria-label="Generated">{made?.text}</output>
        <IconButton icon={RefreshCw} label="Make another" onClick={() => setAgain(again + 1)} />
        <IconButton icon={Copy} label="Copy" disabled={!made}
          onClick={() => made && copy(mode === "password" ? "Password" : "Passphrase", () => call("copy_text", { text: made.text }))} />
      </div>
      {errorMessage ?? (made ? <StrengthMeter strength={made.strength} /> : <div className="strength">&nbsp;</div>)}
      <fieldset className="types">
        <legend>Kind</legend>
        <label><input type="radio" name="mode" checked={mode === "password"} onChange={() => setMode("password")} />Random characters</label>
        <label><input type="radio" name="mode" checked={mode === "passphrase"} onChange={() => setMode("passphrase")} />Words</label>
      </fieldset>
      {mode === "password" ? (
        <>
          <Slider label="Length" min={8} max={64} value={password.length} onChange={(length) => setPassword({ ...password, length })} />
          <div className="two">
            {kind("lower", "Small letters")}
            {kind("upper", "Capital letters")}
            {kind("digits", "Numbers")}
            {kind("symbols", "Symbols")}
          </div>
          <Check label="Avoid characters that look alike" hint="Leaves out 0, O, 1, l and I." checked={password.avoid_lookalikes}
            onChange={(avoid_lookalikes) => setPassword({ ...password, avoid_lookalikes })} />
        </>
      ) : (
        <>
          <Slider label="Words" min={4} max={12} value={phrase.words} onChange={(words) => setPhrase({ ...phrase, words })} />
          <Select label="Between words" value={phrase.separator} onChange={(separator) => setPhrase({ ...phrase, separator })}
            options={[["-", "Dash"], [" ", "Space"], [".", "Dot"], ["_", "Underscore"]]} />
          <div className="two">
            <Check label="Start words with capitals" checked={phrase.capitals} onChange={(capitals) => setPhrase({ ...phrase, capitals })} />
            <Check label="Include a number" checked={phrase.number} onChange={(number) => setPhrase({ ...phrase, number })} />
          </div>
        </>
      )}
      {use && (
        <footer><Button kind="primary" disabled={!made} onClick={() => made && use(made.text)}>Use this</Button></footer>
      )}
    </div>
  );
}

function Slider(
  { label, min, max, value, onChange }: { label: string; min: number; max: number; value: number; onChange: (value: number) => void },
) {
  const list = useId();
  return (
    <Field label={`${label}: ${value}`}>
      {(id) => (
        <input id={id} type="range" min={min} max={max} value={value} aria-label={label} list={list}
          onChange={(event) => onChange(Number(event.target.value))} />
      )}
    </Field>
  );
}
