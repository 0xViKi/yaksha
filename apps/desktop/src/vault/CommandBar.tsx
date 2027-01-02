import { type LucideIcon, Search } from "lucide-react";
import { Fragment, useEffect, useId, useRef, useState } from "react";

import type { Row } from "../bindings/Row";
import { asError, call } from "../ipc";
import { Found, Plate } from "../motion";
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
    call("browse", { query: { view: { kind: "all" }, text: "" } }).then(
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
    ...commands.filter(({ name }) => !wanted || fit(name, wanted) !== null).map((command): Result => ({ kind: "command", command })),
  ];
  useEffect(() => void list.current?.querySelector("[aria-selected=true]")?.scrollIntoView({ block: "nearest" }), [at]);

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
            aria-activedescendant={results.length ? `${id}-${at}` : undefined} placeholder="Search items or type a command" value={text}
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
            <Fragment key={result.kind === "item" ? result.row.id : result.command.name}>
            {(i === 0 || results[i - 1]!.kind !== result.kind) && <li role="presentation" className="group">{result.kind === "command" ? "Commands" : wanted ? "Items" : "Used recently"}</li>}
            <li key={result.kind === "item" ? result.row.id : result.command.name} id={`${id}-${i}`} role="option" aria-selected={i === at}
              onPointerMove={() => i !== at && setAt(i)} onClick={(event) => choose(result, event.shiftKey)}>
              {result.kind === "item"
                ? <><ItemIcon row={result.row} /><Found name={result.row.title} wanted={wanted} /><small>{result.row.subtitle || typeOf(result.row.item_type).one}</small></>
                : <><span className="tile plain" aria-hidden><result.command.icon size={20} /></span><Found name={result.command.name} wanted={wanted} />{result.command.keys && <kbd>{result.command.keys}</kbd>}</>}
              {i === at && <Plate group={id} />}
            </li>
            </Fragment>
          ))}
        </ul>
        {!results.length && <p className="muted none" role="status">Nothing matches. Try fewer letters.</p>}
        <p className="hint"><span><kbd>Enter</kbd> copies the password</span><span><kbd>Shift Enter</kbd> opens the item</span><span><kbd>Esc</kbd> closes</span></p>
      </div>
    </dialog>
  );
}

/** How well a name fits what was typed: the letters must come in order. Lower is better, null is no match. */
export function fit(name: string, wanted: string): number | null {
  const text = name.toLowerCase();
  if (text.startsWith(wanted)) return 0;
  if (text.includes(` ${wanted}`)) return 1;
  if (text.includes(wanted)) return 2;
  let at = -1, gaps = 0;
  for (const letter of wanted.replace(/\s/g, "")) {
    const next = text.indexOf(letter, at + 1);
    if (next < 0) return null;
    if (at >= 0) gaps += next - at - 1;
    at = next;
  }
  return gaps > wanted.length * 2 ? null : 3 + gaps;
}

function best(rows: Row[], text: string): Row[] {
  const wanted = text.trim().toLowerCase();
  return rows
    .flatMap((row) => {
      const scores = [fit(row.title, wanted), row.subtitle.toLowerCase().includes(wanted) || row.website.toLowerCase().includes(wanted) ? 20 : null].filter((n) => n !== null);
      return scores.length ? [{ row, score: Math.min(...scores) }] : [];
    })
    .toSorted((a, b) => a.score - b.score).slice(0, ITEMS).map(({ row }) => row);
}
