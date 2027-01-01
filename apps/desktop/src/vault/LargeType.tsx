import { useEffect } from "react";

import { Dialog } from "../ui";

/** What kind of character it is, in words for a screen reader and as a colour. */
export function kindOf(character: string): { kind: string; name: string } {
  if (/\d/.test(character)) return { kind: "digit", name: character };
  if (/\p{Lu}/u.test(character)) return { kind: "letter", name: `capital ${character}` };
  if (/\p{L}/u.test(character)) return { kind: "letter", name: character };
  return { kind: "symbol", name: character === " " ? "space" : character };
}

/** A secret in large, numbered characters, to read out or type on another device. */
export function LargeType({ title, text, hideAfter, onClose }: { title: string; text: string; hideAfter: number; onClose: () => void }) {
  useEffect(() => {
    const timer = setTimeout(onClose, hideAfter * 1000);
    return () => clearTimeout(timer);
  }, [hideAfter, onClose]);
  return (
    <Dialog title={title} wide onClose={onClose}>
      <ol className="large-type">
        {[...text].map((character, i) => {
          const { kind, name } = kindOf(character);
          return (
            <li key={i} className={kind}>
              <span className="only-heard">{name}</span>
              <b aria-hidden>{character === " " ? "␣" : character}</b>
              <small aria-hidden>{i + 1}</small>
            </li>
          );
        })}
      </ol>
      <p className="muted">It hides by itself after {hideAfter} seconds.</p>
    </Dialog>
  );
}
