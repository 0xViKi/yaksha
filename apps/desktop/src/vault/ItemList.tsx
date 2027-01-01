import { Plus, Search, Star } from "lucide-react";
import { type KeyboardEvent, type RefObject, useEffect, useLayoutEffect, useRef, useState } from "react";

import type { Browse } from "../bindings/Browse";
import type { View } from "../bindings/View";
import { count } from "../format";
import { Button, Message } from "../ui";
import { type ItemType, TYPES, typeOf } from "./types";

/** In rem, so that rows grow with the text size. The style sheet uses the same number. */
const ROW_REM = 4.375;
/** Rows drawn outside the visible part, so that quick scrolling shows no gaps. */
const SPARE = 6;

/** Only the visible rows exist, so that 10,000 items scroll as well as ten. */
export function ItemList(
  { browse, view, text, setText, searchRef, selected, select, create }: {
    browse: Browse | null;
    view: View;
    text: string;
    setText: (text: string) => void;
    searchRef: RefObject<HTMLInputElement | null>;
    selected: string | null;
    select: (id: string) => void;
    create: () => void;
  },
) {
  const box = useRef<HTMLDivElement>(null);
  const [top, setTop] = useState(0);
  const [height, setHeight] = useState(0);
  const rows = browse?.rows ?? [];
  const rowHeight = ROW_REM * parseFloat(getComputedStyle(document.documentElement).fontSize);
  const at = rows.findIndex((row) => row.id === selected);

  useLayoutEffect(() => {
    const element = box.current;
    if (!element) return;
    const observer = new ResizeObserver(() => setHeight(element.clientHeight));
    observer.observe(element);
    return () => observer.disconnect();
  }, []);
  useEffect(() => {
    if (box.current) box.current.scrollTop = 0;
  }, [view, text]);

  const move = (to: number) => {
    const index = Math.max(0, Math.min(rows.length - 1, to));
    const row = rows[index];
    const element = box.current;
    if (!row || !element) return;
    const start = index * rowHeight;
    if (start < element.scrollTop) element.scrollTop = start;
    if (start + rowHeight > element.scrollTop + height) element.scrollTop = start + rowHeight - height;
    select(row.id);
  };
  const onKeyDown = (event: KeyboardEvent) => {
    const page = Math.max(1, Math.floor(height / rowHeight) - 1);
    const moves: Record<string, number> = {
      ArrowDown: at + 1,
      ArrowUp: at < 0 ? 0 : at - 1,
      PageDown: at + page,
      PageUp: at - page,
      Home: 0,
      End: rows.length - 1,
    };
    const to = moves[event.key];
    if (to === undefined) return;
    event.preventDefault();
    move(to);
  };

  const first = Math.max(0, Math.floor(top / rowHeight) - SPARE);
  const visible = rows.slice(first, Math.ceil((top + height) / rowHeight) + SPARE);
  const title = titleOf(view, browse);
  const old = view.kind === "trash" ? browse?.counts.old_trash ?? 0 : 0;
  return (
    <section className="glass pane list" aria-label="Items">
      <div className="search">
        <label className="inner">
          <Search size={20} aria-hidden />
          <input ref={searchRef} type="search" aria-label={`Search ${title}`} placeholder="Search" title="Ctrl+K" autoComplete="off"
            spellCheck={false} value={text} onChange={(event) => setText(event.target.value)}
            onKeyDown={(event) => {
              if (event.key === "ArrowDown" && rows.length) {
                event.preventDefault();
                box.current?.focus();
                if (at < 0) move(0);
              } else if (event.key === "Enter" && rows[0]) select(rows[0].id);
              else if (event.key === "Escape") setText("");
            }} />
        </label>
        <Button kind="primary" icon={Plus} title="Ctrl+N" onClick={create}>New</Button>
      </div>
      <div className="list-title">
        <h2>{title}</h2>
        <span role="status">{browse && count(rows.length, "item")}</span>
      </div>
      {old > 0 && (
        <Message kind="info">{count(old, "item has", "items have")} been here for over 30 days. Yaksha never empties Trash by itself.</Message>
      )}
      {browse && !rows.length && (
        <p className="quiet none">{text ? `Nothing here matches “${text}”. Search covers names, usernames, websites and tags.` : "Nothing here yet."}</p>
      )}
      <div ref={box} className="rows" role="listbox" aria-label={title} tabIndex={0} onKeyDown={onKeyDown}
        aria-activedescendant={visible.some((row) => row.id === selected) ? `row-${selected}` : undefined}
        onScroll={(event) => setTop(event.currentTarget.scrollTop)}>
        <div role="presentation" style={{ height: rows.length * rowHeight }}>
          {visible.map((row, i) => {
            const { icon: Icon, one } = typeOf(row.item_type);
            return (
              <div key={row.id} id={`row-${row.id}`} role="option" className="row" aria-selected={row.id === selected}
                aria-setsize={rows.length} aria-posinset={first + i + 1}
                style={{ transform: `translateY(${(first + i) * rowHeight}px)` }} onClick={() => select(row.id)}>
                <span className="tile" aria-hidden>{row.item_type === "login" ? [...row.title][0]?.toUpperCase() : <Icon size={20} />}</span>
                <span className="texts">
                  <span className="title">{row.title}</span>
                  <span className="subtitle">{row.subtitle || one}</span>
                </span>
                {row.favourite && <Star size={16} fill="currentColor" aria-label="Favourite" />}
              </div>
            );
          })}
        </div>
      </div>
    </section>
  );
}

function titleOf(view: View, browse: Browse | null): string {
  switch (view.kind) {
    case "all": return "All items";
    case "favourites": return "Favourites";
    case "type": return TYPES[view.value as ItemType].many;
    case "folder": return browse?.folders.find((folder) => folder.id === view.value)?.name ?? "Folder";
    case "tag": return view.value;
    case "trash": return "Trash";
  }
}
