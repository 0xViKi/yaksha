import { Minus, Plus } from "lucide-react";
import { type CSSProperties, type ReactNode, useId, useState } from "react";

import { choices, nearest } from "./nearest";

/** A number to drag, step or type. What is typed stays as it is until the field loses the focus. */
export function Amount(
  { label, min, max, step = 1, marks, value, onChange, children }: {
    label: string;
    min: number;
    max: number;
    step?: number;
    /** Numbers to write under the slider. */
    marks?: number[];
    value: number;
    onChange: (value: number) => void;
    /** Goes at the end of the row. */
    children?: ReactNode;
  },
) {
  const id = useId();
  const [typed, setTyped] = useState<string | null>(null);
  /** Stays when the field loses the focus. If it went, what is below would jump away from the pointer. */
  const [impossible, setImpossible] = useState<string | null>(null);
  const share = (at: number) => (at - min) / (max - min);
  const move = (to: number) => {
    setTyped(null);
    setImpossible(null);
    onChange(nearest(to, min, max, step));
  };
  return (
    <div className="amount" role="group" aria-labelledby={`${id}-label`}>
      <label id={`${id}-label`} htmlFor={id}>{label}</label>
      <div className="slide">
        <input type="range" aria-label={`${label}, slider`} min={min} max={max} step={step} value={value} style={{ "--p": share(value) } as CSSProperties}
          onChange={(event) => move(Number(event.target.value))} />
        {marks && <div className="marks" aria-hidden>{marks.map((mark) => <i key={mark} style={{ left: `${share(mark) * 100}%` }}>{mark}</i>)}</div>}
      </div>
      <div className="number">
        <button type="button" aria-label="Fewer" disabled={value <= min} onClick={() => move(value - step)}><Minus size={18} aria-hidden /></button>
        <input id={id} type="text" inputMode="numeric" autoComplete="off" maxLength={4}
          role="spinbutton" aria-valuenow={value} aria-valuemin={min} aria-valuemax={max} aria-describedby={`${id}-hint`}
          value={typed ?? value}
          onChange={(event) => {
            const text = event.target.value.replace(/\D/g, "");
            const possible = nearest(Number(text), min, max, step);
            setTyped(text);
            setImpossible(text === String(possible) ? null : text);
            onChange(possible);
          }}
          onBlur={() => setTyped(null)}
          onKeyDown={(event) => {
            const by = { ArrowUp: step, ArrowDown: -step, PageUp: step * 10, PageDown: -step * 10 }[event.key];
            if (!by) return;
            event.preventDefault();
            move(value + by);
          }} />
        <button type="button" aria-label="More" disabled={value >= max} onClick={() => move(value + step)}><Plus size={18} aria-hidden /></button>
      </div>
      {children}
      <p id={`${id}-hint`} className={impossible !== null ? "hint warn" : "only-heard"} role="status">
        {impossible !== null ? `${impossible || "An empty field"} isn't possible here, so Yaksha uses ${value}.` : choices(min, max, step)}
      </p>
    </div>
  );
}
