// The small movements of the app. Each one answers something the person did, and moves only transform and opacity.
import { type CSSProperties, useLayoutEffect, useRef } from "react";

const EASE = "cubic-bezier(0.2, 0.8, 0.2, 1)";
/** Calm in Settings, or the computer's own wish for less motion. */
export const still = () => document.documentElement.classList.contains("still") || matchMedia("(prefers-reduced-motion: reduce)").matches;

const last = new Map<string, DOMRect>();
/** The mark behind the chosen one of a group. Put it into the chosen element: it glides there from where it was. */
export function Plate({ group }: { group: string }) {
  const plate = useRef<HTMLElement>(null);
  useLayoutEffect(() => {
    const element = plate.current!;
    const from = last.get(group), to = element.getBoundingClientRect();
    last.delete(group);
    if (from && to.width && to.height && !still() && (from.x !== to.x || from.y !== to.y))
      element.animate([{ transformOrigin: "0 0", transform: `translate(${from.x - to.x}px, ${from.y - to.y}px) scale(${from.width / to.width}, ${from.height / to.height})` }, { transformOrigin: "0 0", transform: "none" }], { duration: 180, easing: EASE });
    return () => void last.set(group, element.getBoundingClientRect());
  }, [group]);
  return <i ref={plate} className="plate" aria-hidden />;
}

/** Lets the parts of a grid glide to their new places. Call `before` right before they change. */
export function useGlide(changed: unknown) {
  const grid = useRef<HTMLDivElement>(null);
  const places = useRef(new Map<Element, DOMRect>());
  useLayoutEffect(() => {
    for (const [part, from] of places.current) {
      const to = part.getBoundingClientRect();
      if (part.isConnected && (from.x !== to.x || from.y !== to.y)) part.animate([{ transform: `translate(${from.x - to.x}px, ${from.y - to.y}px)` }, { transform: "none" }], { duration: 260, easing: EASE });
    }
    places.current.clear();
  }, [changed]);
  const before = () => {
    places.current = new Map(still() ? [] : [...grid.current?.children ?? []].map((part) => [part, part.getBoundingClientRect()]));
  };
  return { grid, before };
}

/** A secret that was just revealed: it resolves from left to right, with digits and symbols in their own colours. */
export function Resolved({ text }: { text: string }) {
  const letters = [...text];
  if (letters.length > 64) return <span className="shown-secret">{text}</span>;
  return (
    <span className="shown-secret resolving">
      {letters.map((letter, i) => <span key={i} className={/\d/.test(letter) ? "digit" : /[\p{L}\s]/u.test(letter) ? undefined : "symbol"} style={{ "--i": i } as CSSProperties}>{letter}</span>)}
    </span>
  );
}

/** A name with the letters that were typed lit up. */
export function Found({ name, wanted }: { name: string; wanted: string }) {
  const low = name.toLowerCase(), whole = wanted ? low.indexOf(wanted) : -1;
  if (!wanted) return <span>{name}</span>;
  const hits = new Set<number>();
  if (whole >= 0) for (let i = 0; i < wanted.length; i++) hits.add(whole + i);
  else {
    let at = -1;
    for (const letter of wanted.replace(/\s/g, "")) {
      at = low.indexOf(letter, at + 1);
      if (at < 0) return <span>{name}</span>;
      hits.add(at);
    }
  }
  return <span>{[...name].map((letter, i) => (hits.has(i) ? <mark key={i}>{letter}</mark> : letter))}</span>;
}
