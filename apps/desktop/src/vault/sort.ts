import type { Row } from "../bindings/Row";
import type { Strength } from "../bindings/Strength";

export type Column = "title" | "username" | "website" | "modified" | "strength";
export type Order = { by: Column; up: boolean };

const LEVELS: Strength[] = ["very_weak", "weak", "fair", "strong", "very_strong"];
export const level = (strength: Strength | null) => (strength ? LEVELS.indexOf(strength) + 1 : 0);

const words = new Intl.Collator(undefined, { sensitivity: "base", numeric: true });
const usernameOf = (row: Row) => (row.has_username ? row.subtitle : "");

/** Rows come sorted by name. Equal ones keep that order. */
export function sorted(rows: Row[], { by, up }: Order): Row[] {
  const compare: Record<Column, (a: Row, b: Row) => number> = {
    title: (a, b) => words.compare(a.title, b.title),
    username: (a, b) => words.compare(usernameOf(a), usernameOf(b)),
    website: (a, b) => words.compare(a.website, b.website),
    modified: (a, b) => a.modified - b.modified,
    strength: (a, b) => level(a.strength) - level(b.strength),
  };
  return rows.toSorted((a, b) => (up ? 1 : -1) * compare[by](a, b));
}

/** Items used since unlocking first, then the ones that changed last. */
export function recent(rows: Row[], used: string[], amount: number): Row[] {
  const byId = new Map(rows.map((row) => [row.id, row]));
  const first = used.flatMap((id) => byId.get(id) ?? []);
  const rest = rows.filter((row) => !used.includes(row.id)).toSorted((a, b) => b.modified - a.modified);
  return [...first, ...rest].slice(0, amount);
}
