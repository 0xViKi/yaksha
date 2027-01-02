// What can be done with an item from anywhere: open it, and copy a part of it.
import { Check as Tick, Globe, KeyRound, Timer, type LucideIcon, User } from "lucide-react";
import { createContext, useContext } from "react";

import type { Row } from "../bindings/Row";
import type { What } from "../bindings/What";
import { Fuse, useBurning } from "../ui";
import { typeOf } from "./types";

export type Actions = {
  /** Reads the lists again, after an item was changed from one of them. */
  changed: () => void;
  open: (id: string) => void;
  copy: (id: string, title: string, what: What) => void;
};

export const ItemActions = createContext<Actions>({ changed: () => {}, open: () => {}, copy: () => {} });
export const useItemActions = () => useContext(ItemActions);

export const PARTS: Record<What, { name: string; icon: LucideIcon; keys: string; has: (row: Row) => boolean }> = {
  username: { name: "Username", icon: User, keys: "Ctrl+B", has: (row) => row.has_username },
  password: { name: "Password", icon: KeyRound, keys: "Ctrl+C", has: (row) => row.has_password },
  code: { name: "Code", icon: Timer, keys: "Ctrl+T", has: (row) => row.has_code },
  website: { name: "Website", icon: Globe, keys: "Ctrl+Shift+U", has: (row) => !!row.website },
};
export const EVERY = Object.keys(PARTS) as What[];

/** The name of a button in `Fuse`, for one part of one item. */
export const burnOf = (id: string, what: What) => `${id} ${what}`;

/** Copy buttons for the parts that an item has. */
export function CopyButtons(
  { row, parts = EVERY, named, tabIndex, bar }: { row: Row; parts?: What[]; named?: boolean; tabIndex?: number; bar?: boolean },
) {
  const { copy } = useItemActions();
  const burning = useBurning();
  return (
    <div className={`copy-buttons ${named ? "named" : ""}`}>
      {parts.filter((what) => PARTS[what].has(row)).map((what) => {
        const { name, icon: Icon, keys } = PARTS[what];
        const label = bar ? `Copy ${name.toLowerCase()} (${keys})` : `Copy ${name.toLowerCase()} of ${row.title}`;
        return (
          <button key={what} type="button" className={`copy-button ${burning === burnOf(row.id, what) ? "copied" : ""}`} aria-label={label} title={bar ? label : `Copy ${name.toLowerCase()}`}
            tabIndex={tabIndex} onClick={() => copy(row.id, row.title, what)}>
            <Icon size={20} aria-hidden /><Tick className="tick" size={20} aria-hidden />
            {named && <span>{name}</span>}
            <Fuse what={burnOf(row.id, what)} />
          </button>
        );
      })}
    </div>
  );
}

export function ItemIcon({ row }: { row: Pick<Row, "title" | "item_type"> }) {
  const { icon: Icon } = typeOf(row.item_type);
  return <span className="tile" aria-hidden>{row.item_type === "login" ? [...row.title][0]?.toUpperCase() : <Icon size={20} />}</span>;
}

/** The icon and name that open an item. */
export function OpenButton({ row, tabIndex }: { row: Row; tabIndex?: number }) {
  const { open } = useItemActions();
  return (
    <button type="button" className="open" tabIndex={tabIndex} onClick={() => open(row.id)}>
      <ItemIcon row={row} />
      <span className="texts">
        <span className="title">{row.title}</span>
        <span className="subtitle">{row.subtitle || typeOf(row.item_type).one}</span>
      </span>
    </button>
  );
}
