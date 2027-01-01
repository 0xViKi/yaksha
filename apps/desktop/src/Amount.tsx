import { Minus, Plus } from "lucide-react";
import { useId, useState } from "react";

import { choices, nearest } from "./nearest";
import { IconButton } from "./ui";

/** A number to drag, step or type. What is typed stays as it is until the field loses the focus. */
export function Amount(
  { label, min, max, step = 1, value, onChange }: {
    label: string;
    min: number;
    max: number;
    step?: number;
    value: number;
    onChange: (value: number) => void;
  },
) {
  const id = useId();
  const [typed, setTyped] = useState<string | null>(null);
  const impossible = typed !== null && typed !== String(value);
  const move = (to: number) => {
    setTyped(null);
    onChange(nearest(to, min, max, step));
  };
  return (
    <div className="amount" role="group" aria-labelledby={`${id}-label`}>
      <label id={`${id}-label`} htmlFor={id}>{label}</label>
      <input type="range" aria-label={`${label}, slider`} min={min} max={max} step={step} value={value}
        onChange={(event) => move(Number(event.target.value))} />
      <div className="stepper">
        <IconButton icon={Minus} label="Fewer" disabled={value <= min} onClick={() => move(value - step)} />
        <input id={id} className="input secret" type="text" inputMode="numeric" autoComplete="off" maxLength={4}
          role="spinbutton" aria-valuenow={value} aria-valuemin={min} aria-valuemax={max} aria-describedby={`${id}-hint`}
          value={typed ?? value}
          onChange={(event) => {
            const text = event.target.value.replace(/\D/g, "");
            setTyped(text);
            onChange(nearest(Number(text), min, max, step));
          }}
          onBlur={() => setTyped(null)}
          onKeyDown={(event) => {
            const by = { ArrowUp: step, ArrowDown: -step, PageUp: step * 10, PageDown: -step * 10 }[event.key];
            if (!by) return;
            event.preventDefault();
            move(value + by);
          }} />
        <IconButton icon={Plus} label="More" disabled={value >= max} onClick={() => move(value + step)} />
      </div>
      <p id={`${id}-hint`} className={`hint ${impossible ? "warn" : ""}`} role="status">
        {impossible ? `${typed || "An empty field"} isn't possible here, so Yaksha uses ${value}.` : choices(min, max, step)}
      </p>
    </div>
  );
}
