import { CornerDownLeft, type LucideIcon, Search } from "lucide-react";
import { useEffect, useId, useRef, useState } from "react";

import type { Row } from "../bindings/Row";
import { asError, call } from "../ipc";
import { useModal, useToast } from "../ui";
import { ItemIcon, useItemActions } from "./actions";
import { recent } from "./sort";
import { typeOf } from "./types";

export type Command = { name: string; icon: LucideIcon; keys?: string; run: () => void };
type Result = { kind: "item"; row: Row } | { kind: "command"; command: Command };

const ITEMS = 7;

/** Finds items and commands. It searches names, usernames, websites and tags, never secrets. */
export function CommandBar({ commands, used, onClose }: { commands: Command[]; used: string[]; onClose: () => void }) {
  const [text, setText] = useState("");
  const [rows, setRows] = useState<Row[]>([]);
  const [at, setAt] = useState(0);
  const { open, copy } = useItemActions();
  const toast = useToast();
  const list = useRef<HTMLUListElement>(null);
  const id = useId();
  const dialog = useModal();
  useEffect(() => {
    let current = true;
    call("browse", { query: { view: { kind: "all" }, text } }).then(
      (found) => {
        if (!current) return;
        setRows(text.trim() ? best(found.rows, text) : recent(found.rows, used, 5));
        setAt(0);
      },
      (error) => toast(asError(error).message),
    );
    return () => {
      current = false;
    };
  }, [text, used, toast]);

  const wanted = text.trim().toLowerCase();
  const results: Result[] = [
    ...rows.map((row): Result => ({ kind: "item", row })),
    ...commands.filter(({ name }) => name.toLowerCase().includes(wanted)).map((command): Result => ({ kind: "command", command })),
  ];
  useEffect(() => list.current?.querySelector("[aria-selected=true]")?.scrollIntoView({ block: "nearest" }), [at]);

  const choose = (result: Result | undefined, toOpen: boolean) => {
    if (!result) return;
    onClose();
    if (result.kind === "command") result.command.run();
    else if (toOpen || !result.row.has_password) open(result.row.id);
    else copy(result.row.id, result.row.title, "password");
  };
  return (
    <dialog ref={dialog} className="command-bar" aria-label="Find or do anything" onCancel={(event) => {
      event.preventDefault();
      onClose();
    }} onClick={(event) => event.target === event.currentTarget && onClose()}>
      <div>
        <label className="ask-field">
          <Search size={20} aria-hidden />
          <input type="text" role="combobox" aria-label="Find or do anything" aria-expanded aria-controls={id} autoFocus autoComplete="off" spellCheck={false}
            aria-activedescendant={results.length ? `${id}-${at}` : undefined} placeholder="Type a name, or “lock”" value={text}
            onChange={(event) => setText(event.target.value)} onKeyDown={(event) => {
              const step = { ArrowDown: 1, ArrowUp: -1 }[event.key];
              if (step) {
                event.preventDefault();
                setAt((at + step + results.length) % (results.length || 1));
              } else if (event.key === "Enter") {
                event.preventDefault();
                choose(results[at], event.shiftKey);
              }
            }} />
        </label>
        <ul ref={list} id={id} role="listbox" aria-label="Results">
          {results.map((result, i) => (
            <li key={result.kind === "item" ? result.row.id : result.command.name} id={`${id}-${i}`} role="option" aria-selected={i === at}
              onPointerMove={() => i !== at && setAt(i)} onClick={(event) => choose(result, event.shiftKey)}>
              {result.kind === "item"
                ? <><ItemIcon row={result.row} /><span>{result.row.title}</span><small>{result.row.subtitle || typeOf(result.row.item_type).one}</small></>
                : <><span className="tile plain" aria-hidden><result.command.icon size={20} /></span><span>{result.command.name}</span>{result.command.keys && <kbd>{result.command.keys}</kbd>}</>}
            </li>
          ))}
        </ul>
        {!results.length && <p className="muted none" role="status">Nothing matches. Try fewer letters.</p>}
        <p className="hint"><CornerDownLeft size={15} aria-hidden /> Enter copies the password. Shift+Enter opens the item. Esc closes.</p>
      </div>
    </dialog>
  );
}

/** Names that start with the text come first. */
function best(rows: Row[], text: string): Row[] {
  const wanted = text.trim().toLowerCase();
  const rank = ({ title }: Row) => {
    const name = title.toLowerCase();
    return name.startsWith(wanted) ? 0 : name.includes(wanted) ? 1 : 2;
  };
  return rows.toSorted((a, b) => rank(a) - rank(b)).slice(0, ITEMS);
}
