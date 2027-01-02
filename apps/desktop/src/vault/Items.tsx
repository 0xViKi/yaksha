import { ArrowDownWideNarrow, ArrowUpRight, Columns2, LayoutGrid, type LucideIcon, Rows3, Search, Star, Table2, Trash2 } from "lucide-react";
import { type KeyboardEvent, type RefObject, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";

import type { Browse } from "../bindings/Browse";
import type { Density } from "../bindings/Density";
import type { ItemsMode } from "../bindings/ItemsMode";
import type { Row } from "../bindings/Row";
import type { View } from "../bindings/View";
import { ago, count } from "../format";
import { asError, call } from "../ipc";
import { type Choice, Drop, Message, Panel, Segments, useToast } from "../ui";
import { CopyButtons, EVERY, OpenButton, PARTS, useItemActions } from "./actions";
import { type Column, level, type Order, sorted } from "./sort";
import { type ItemType, TYPES } from "./types";

type Mode = ItemsMode;

/** In rem, so that everything grows with the text size. */
const SIZES: Record<Mode, { height: number; gap: number; width?: number }> = {
  split: { height: 3.5, gap: 0.125 },
  list: { height: 3.75, gap: 0 },
  grid: { height: 8, gap: 0.75, width: 16 },
  table: { height: 2.875, gap: 0 },
};
/** Rows grow and shrink with the density. */
const DENSITY: Record<Density, number> = { compact: 0.84, comfortable: 1, spacious: 1.2 };
/** Lines drawn outside the visible part, so that quick scrolling shows no gaps. */
const SPARE = 4;

const MODES: [Mode, string, LucideIcon][] = [["split", "Split view", Columns2], ["list", "List", Rows3], ["grid", "Grid", LayoutGrid], ["table", "Table", Table2]];
const SORTS: [string, Order | null][] = [["Name", null], ["Last changed", { by: "modified", up: false }], ["Weakest first", { by: "strength", up: true }]];

const COLUMNS: [Column, string][] = [
  ["title", "Name"], ["username", "Username"], ["website", "Website"], ["modified", "Changed"], ["strength", "Strength"],
];

/** Only the visible items exist, so that 10,000 scroll as well as ten. */
export function Items(
  { browse, view, mode, title, text, setText, filterRef, selected, setMode, density }: {
    browse: Browse | null;
    view: View;
    mode: Mode;
    text: string;
    setText: (text: string) => void;
    filterRef: RefObject<HTMLInputElement | null>;
    selected: string | null;
    title: string;
    setMode: (mode: Mode) => void;
    density: Density;
  },
) {
  const { open } = useItemActions();
  const box = useRef<HTMLDivElement>(null);
  const [top, setTop] = useState(0);
  const [space, setSpace] = useState({ width: 0, height: 0 });
  const [order, setOrder] = useState<Order | null>(null);
  /** The item that the keyboard is at. */
  const [at, setAt] = useState<string | null>(null);
  const focusNext = useRef(false);

  const [menu, setMenu] = useState<{ row: Row; x: number; y: number } | null>(null);
  // The rows follow one another in only after a change between tiles and table.
  const [fresh, setFresh] = useState(false);
  const was = useRef(mode);
  useEffect(() => {
    if (was.current === mode) return;
    was.current = mode;
    setFresh(true);
    const timer = setTimeout(() => setFresh(false), 600);
    return () => clearTimeout(timer);
  }, [mode]);
  const sortField = useRef<HTMLButtonElement>(null);
  const [sorting, setSorting] = useState(false);
  const letter = useRef<HTMLDivElement>(null);
  const quiet = useRef(0);

  const rows = useMemo(() => {
    const found = browse?.rows ?? [];
    return order ? sorted(found, order) : found;
  }, [browse, mode, order]);

  const rem = parseFloat(getComputedStyle(document.documentElement).fontSize);
  const { gap, width, ...size } = SIZES[mode];
  const height = size.height * DENSITY[density];
  const line = (height + gap) * rem;
  const columns = width ? Math.max(1, Math.floor((space.width + gap * rem) / ((width + gap) * rem))) : 1;
  const columnWidth = (space.width - (columns - 1) * gap * rem) / columns;
  const first = Math.max(0, Math.floor(top / line) - SPARE) * columns;
  const visible = rows.slice(first, (Math.ceil((top + space.height) / line) + SPARE) * columns);
  // Tab stops at one item only, so that the list takes one step and not thousands.
  const current = [at, selected].find((id) => id && visible.some((row) => row.id === id)) ?? visible[0]?.id;

  useLayoutEffect(() => {
    const element = box.current;
    if (!element) return;
    // Without the padding, which makes room for the glow of the tiles.
    const measure = () => {
      const { paddingLeft, paddingRight, paddingTop, paddingBottom } = getComputedStyle(element);
      setSpace({
        width: element.clientWidth - parseFloat(paddingLeft) - parseFloat(paddingRight),
        height: element.clientHeight - parseFloat(paddingTop) - parseFloat(paddingBottom),
      });
    };
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(element);
    return () => observer.disconnect();
    // Each mode has a box of its own. The old one has no size once it is gone.
  }, [mode, density]);
  useLayoutEffect(() => {
    if (box.current) box.current.scrollTop = 0;
    setTop(0);
  }, [view, text, mode]);
  useEffect(() => {
    if (!focusNext.current) return;
    focusNext.current = false;
    box.current?.querySelector<HTMLElement>(`[data-id="${at}"] .open`)?.focus({ preventScroll: true });
  });

  const move = (to: number) => {
    const index = Math.max(0, Math.min(rows.length - 1, to));
    const row = rows[index];
    const element = box.current;
    if (!row || !element) return;
    const start = Math.floor(index / columns) * line;
    if (start < element.scrollTop) element.scrollTop = start;
    if (start + line > element.scrollTop + space.height) element.scrollTop = start + line - space.height;
    setTop(element.scrollTop);
    setAt(row.id);
    focusNext.current = true;
    if (mode === "split") open(row.id);
  };
  const onKeyDown = (event: KeyboardEvent) => {
    if (event.ctrlKey || event.metaKey || event.altKey) return;
    const here = (event.target as HTMLElement).closest<HTMLElement>("[data-id]")?.dataset.id ?? selected;
    const from = rows.findIndex((row) => row.id === here);
    const page = Math.max(1, Math.floor(space.height / line) - 1) * columns;
    const moves: Record<string, number> = {
      ArrowDown: from < 0 ? 0 : from + columns,
      ArrowUp: from - columns < 0 ? 0 : from - columns,
      ...(mode === "grid" && { ArrowRight: from + 1, ArrowLeft: from - 1 }),
      PageDown: from + page,
      PageUp: from - page,
      Home: 0,
      End: rows.length - 1,
    };
    const to = moves[event.key];
    if (to === undefined) return;
    event.preventDefault();
    move(to);
  };
  // The arrows also work before anything has the focus.
  const keys = useRef(onKeyDown);
  keys.current = onKeyDown;
  useEffect(() => {
    const listener = (event: globalThis.KeyboardEvent) => {
      if (document.activeElement === document.body && /^Arrow(Up|Down)$/.test(event.key)) keys.current(event as unknown as KeyboardEvent);
    };
    window.addEventListener("keydown", listener);
    return () => window.removeEventListener("keydown", listener);
  }, []);

  const old = view.kind === "trash" ? browse?.counts.old_trash ?? 0 : 0;
  const place = (i: number) => ({
    transform: `translate(${(i % columns) * (columnWidth + gap * rem)}px, ${Math.floor(i / columns) * line}px)`,
    width: columnWidth,
    "--i": Math.min(i - first, 14),
    height: height * rem,
  });
  const scroller = {
    ref: box,
    onKeyDown,
    onScroll: (event: React.UIEvent<HTMLDivElement>) => {
      const { scrollTop, scrollHeight, clientHeight, offsetTop } = event.currentTarget;
      setTop(scrollTop);
      // The first letter of what is on top, beside the thumb.
      const sign = letter.current;
      if (!sign || rows.length < 20) return;
      const row = rows[Math.min(rows.length - 1, Math.floor(scrollTop / line) * columns)];
      sign.textContent = [...(row?.title ?? "")][0]?.toUpperCase() ?? "";
      const thumb = Math.max(40, (clientHeight / scrollHeight) * clientHeight);
      sign.style.transform = `translateY(${offsetTop + (scrollTop / (scrollHeight - clientHeight || 1)) * (clientHeight - thumb) + thumb / 2 - 20}px)`;
      sign.classList.add("seen");
      clearTimeout(quiet.current);
      quiet.current = window.setTimeout(() => sign.classList.remove("seen"), 700);
    },
    onContextMenu: (event: React.MouseEvent) => {
      const id = (event.target as HTMLElement).closest<HTMLElement>("[data-id]")?.dataset.id;
      const row = rows.find((row) => row.id === id);
      if (!row) return;
      event.preventDefault();
      setMenu({ row, x: event.clientX, y: event.clientY });
    },
  };
  const all = Math.ceil(rows.length / columns) * line;

  const head = (
    <div className="list-head">
      <h1>{title}</h1>
      <span className="muted" role="status">{browse && rows.length.toLocaleString()}<span className="only-heard"> items</span></span>
      <label className="filter">
        <Search size={18} aria-hidden />
        <input ref={filterRef} type="search" aria-label={`Filter ${title}`} placeholder="Filter" title="Ctrl+F" autoComplete="off" spellCheck={false}
          value={text} onChange={(event) => setText(event.target.value)} onKeyDown={(event) => {
            if (event.key === "ArrowDown" && rows.length) {
              event.preventDefault();
              move(0);
            } else if (event.key === "Enter" && rows[0]) open(rows[0].id);
            else if (event.key === "Escape" && text) {
              event.stopPropagation();
              setText("");
            }
          }} />
      </label>
      {mode !== "table" && (
        <>
          <button ref={sortField} type="button" className="icon-button sort" aria-label="Sort" title="Sort" aria-haspopup="menu" onClick={() => setSorting(true)}><ArrowDownWideNarrow size={18} aria-hidden /></button>
          {sorting && <Drop at={sortField} names={SORTS.map(([name]) => ({ name }))} chosen={Math.max(0, SORTS.findIndex(([, by]) => by?.by === order?.by))}
            onChoose={(i) => setOrder(SORTS[i]![1])} onClose={() => setSorting(false)} />}
        </>
      )}
      <Segments label="Show as" hideLabel value={mode} onChange={setMode} options={MODES.map(([value, name, Icon]) =>
        [value, <span key={value} title={name}><Icon size={17} aria-hidden /><span className="only-heard">{name}</span></span>])} />
    </div>
  );
  const notes = (
    <>
      <div ref={letter} className="scroll-letter" aria-hidden />
      {menu && <ItemMenu {...menu} close={() => setMenu(null)} />}
      {old > 0 && (
        <Message kind="info">{count(old, "item has", "items have")} been here for over 30 days. Yaksha never empties Trash by itself.</Message>
      )}
      {browse && !rows.length && (
        <p className="muted none">{text ? `Nothing here matches “${text}”. The filter covers names, usernames, websites and tags.` : "Nothing here yet."}</p>
      )}
    </>
  );

  if (mode === "grid") {
    return (
      <section className={`items grid ${fresh ? "fresh" : ""}`} aria-label="Items">
        {head}
        {notes}
        <div {...scroller} className="rows">
          <ul className="set" aria-label={title} style={{ height: all }}>
            {visible.map((row, i) => (
              <Panel as="li" key={row.id} className={`item-tile ${row.id === selected ? "selected" : ""}`} data-id={row.id}
                aria-setsize={rows.length} aria-posinset={first + i + 1} style={place(first + i)}>
                <OpenButton row={row} tabIndex={row.id === current ? 0 : -1} />
                {row.favourite && <Favourite />}
                <CopyButtons row={row} tabIndex={row.id === current ? 0 : -1} />
              </Panel>
            ))}
          </ul>
        </div>
      </section>
    );
  }
  if (mode === "split" || mode === "list") {
    return (
      <Panel className={`items ${mode} ${fresh ? "fresh" : ""}`} aria-label="Items" inside="items-inside">
        {head}
        {notes}
        <div {...scroller} className="rows">
          <ul aria-label={title} style={{ height: all }}>
            {visible.map((row, i) => (
              <li key={row.id} className={`row ${row.id === selected ? "selected" : ""}`} data-id={row.id} aria-setsize={rows.length}
                aria-posinset={first + i + 1} aria-current={row.id === selected || undefined} style={place(first + i)}>
                <OpenButton row={row} tabIndex={row.id === current ? 0 : -1} />
                {row.favourite && <Favourite />}
                {mode === "list" && <><span className="website">{row.website}</span><span className="when">{ago(row.modified)}</span></>}
                <CopyButtons row={row} parts={mode === "list" ? EVERY : ["username", "password"]} tabIndex={row.id === current ? 0 : -1} />
              </li>
            ))}
          </ul>
        </div>
      </Panel>
    );
  }
  return (
    <Panel className={`items as-table ${fresh ? "fresh" : ""}`} aria-label="Items" inside="items-inside">
      {head}
      {notes}
      <div className="table" role="table" aria-label={title} aria-rowcount={rows.length + 1}>
        <div role="rowgroup">
          <div className="table-row table-head" role="row" aria-rowindex={1}>
            {COLUMNS.map(([column, name]) => (
              <span key={column} role="columnheader" className={column}
                aria-sort={order?.by === column ? (order.up ? "ascending" : "descending") : "none"}>
                <button type="button" onClick={() => setOrder({ by: column, up: order?.by === column ? !order.up : true })}>
                  {name}<span aria-hidden>{order?.by === column && (order.up ? " ▲" : " ▼")}</span>
                </button>
              </span>
            ))}
            <span role="columnheader" className="tools"><span className="only-heard">Copy</span></span>
          </div>
        </div>
        <div {...scroller} className="rows" role="rowgroup">
          <div role="presentation" style={{ height: all }}>
            {visible.map((row, i) => (
              <TableRow key={row.id} row={row} selected={row.id === selected} tabIndex={row.id === current ? 0 : -1} index={first + i + 2}
                style={place(first + i)} />
            ))}
          </div>
        </div>
      </div>
    </Panel>
  );
}

/** What the right button offers for one item. */
function ItemMenu({ row, x, y, close }: { row: Row; x: number; y: number; close: () => void }) {
  const { open, copy, changed } = useItemActions();
  const at = useMemo(() => ({ x, y }), [x, y]);
  const toast = useToast();
  const failed = (error: unknown) => toast(asError(error).message);
  const parts = EVERY.filter((what) => PARTS[what].has(row));
  const acts: [Choice, () => void][] = [
    [{ name: "Open", icon: ArrowUpRight, keys: "Enter" }, () => open(row.id)],
    ...parts.map((what, i): [Choice, () => void] => [
      { name: `Copy ${PARTS[what].name.toLowerCase()}`, icon: PARTS[what].icon, keys: PARTS[what].keys, line: !i }, () => copy(row.id, row.title, what)]),
    [{ name: row.favourite ? "Remove from favourites" : "Add to favourites", icon: Star, line: true },
      () => void call("set_favourite", { id: row.id, favourite: !row.favourite }).then(changed, failed)],
    [{ name: "Move to Trash", icon: Trash2, danger: true }, () => void call("trash", { id: row.id }).then(() => {
      changed();
      toast(`“${row.title}” is in Trash.`);
    }, failed)],
  ];
  return <Drop at={at} names={acts.map(([choice]) => choice)} onChoose={(i) => acts[i]![1]()} onClose={close} />;
}

const Favourite = () => <Star className="star" size={16} fill="currentColor" role="img" aria-hidden={false} aria-label="Favourite" />;

function TableRow(
  { row, selected, tabIndex, index, style }: { row: Row; selected: boolean; tabIndex: number; index: number; style: React.CSSProperties },
) {
  const { open } = useItemActions();
  const bars = level(row.strength);
  return (
    <div className={`row table-row ${selected ? "selected" : ""}`} role="row" aria-rowindex={index} aria-current={selected || undefined} data-id={row.id}
      style={style} onClick={(event) => {
        if (!(event.target as HTMLElement).closest("button")) open(row.id);
      }}>
      <span role="cell" className="title"><OpenButton row={row} tabIndex={tabIndex} />{row.favourite && <Favourite />}</span>
      <span role="cell" className="username">{row.has_username ? row.subtitle : ""}</span>
      <span role="cell" className="website">{row.website}</span>
      <span role="cell" className="modified">{ago(row.modified)}</span>
      <span role="cell" className="strength-cell">
        {bars > 0 && (
          <span className={`bars ${bars < 3 ? "low" : ""}`} role="img" aria-label={`Strength ${bars} of 5`} title={`Strength ${bars} of 5`}>
            {[1, 2, 3, 4, 5].map((bar) => <i key={bar} className={bar <= bars ? "on" : ""} />)}
          </span>
        )}
      </span>
      <span role="cell" className="tools"><CopyButtons row={row} parts={["username", "password"]} tabIndex={tabIndex} /></span>
    </div>
  );
}

export function titleOf(view: View, browse: Browse | null): string {
  switch (view.kind) {
    case "all": return "All items";
    case "favourites": return "Favourites";
    case "type": return TYPES[view.value as ItemType].many;
    case "folder": return browse?.folders.find((folder) => folder.id === view.value)?.name ?? "Folder";
    case "tag": return view.value;
    case "trash": return "Trash";
    case "weak": return "Weak passwords";
    case "reused": return "Reused passwords";
    case "old": return "Old passwords";
  }
}
