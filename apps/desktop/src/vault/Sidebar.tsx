import { ChevronDown, ChevronRight, Clock3, Dices, Folder, FolderPlus, Gauge, HardDrive, Layers, type LucideIcon, PanelLeftClose, PanelLeftOpen, Pencil, Settings, ShieldCheck, Star, Tag, Trash2, Vault as VaultIcon } from "lucide-react";
import { type KeyboardEvent, type ReactNode, useEffect, useRef, useState } from "react";

import type { Browse } from "../bindings/Browse";
import type { ExplorerPart } from "../bindings/ExplorerPart";
import type { FolderView } from "../bindings/FolderView";
import type { View } from "../bindings/View";
import { Mark } from "../Mark";
import { Plate } from "../motion";
import { PRODUCT } from "../product";
import { FolderDialog } from "./folders";
import { type ItemType, TYPES } from "./types";

export type Stop = "dashboard" | "vault" | "generator" | "security" | "backups" | "settings";
/** `recent` is put together by the page. */
export type Place = View | { kind: "recent" };

const STOPS: [Stop, string, LucideIcon, string?][] = [
  ["dashboard", "Dashboard", Gauge], ["vault", "Vault", VaultIcon], ["generator", "Password generator", Dices, "Ctrl+G"],
  ["security", "Security Centre", ShieldCheck], ["backups", "Backups", HardDrive], ["settings", "Settings", Settings, "Ctrl+,"],
];

type Props = {
  current: Stop;
  place: Place;
  browse: Browse | null;
  compact: boolean;
  setCompact: (compact: boolean) => void;
  go: (stop: Stop) => void;
  choose: (place: Place) => void;
  changed: () => void;
  /** How many findings wait in the Security Centre. */
  findings: number;
  alarm: boolean;
  /** Which parts of the explorer are closed. "all" closes the explorer itself. */
  shut: ExplorerPart[];
  setShut: (shut: ExplorerPart[]) => void;
};

export function Sidebar(props: Props) {
  const { current, compact, setCompact, go, findings, alarm, shut, setShut } = props;
  const closed = shut.includes("all");
  const [fly, setFly] = useState(false);
  const wait = useRef(0);
  const nav = useRef<HTMLElement>(null);
  const close = (soon = 0) => {
    clearTimeout(wait.current);
    wait.current = window.setTimeout(() => setFly(false), soon);
  };
  useEffect(() => setFly(false), [compact, current]);
  /** Up and down move through everything in the side bar. */
  const onKeyDown = (event: KeyboardEvent) => {
    const step = { ArrowDown: 1, ArrowUp: -1 }[event.key];
    if (event.key === "Escape" && fly) return setFly(false);
    if (!step) return;
    const all = [...nav.current?.querySelectorAll<HTMLElement>("button") ?? []].filter((button) => button.offsetParent && !button.closest("[inert]"));
    const at = all.indexOf(document.activeElement as HTMLElement);
    event.preventDefault();
    all[(at + step + all.length) % all.length]?.focus();
  };
  return (
    <nav ref={nav} className={`sidebar ${compact ? "compact" : ""}`} aria-label="Main" onKeyDown={onKeyDown}>
      <div className="side-brand" data-tauri-drag-region="deep"><Mark size={30} />{!compact && <strong>{PRODUCT}</strong>}</div>
      <ul className="stops">
        {STOPS.map(([stop, name, Icon, keys]) => {
          const n = stop === "security" ? findings : 0;
          return (
            <li key={stop} className={`at-${stop}`} onPointerOver={() => compact && stop === "vault" && (clearTimeout(wait.current), setFly(true))}
              onPointerLeave={() => stop === "vault" && close(180)}>
              {current === stop && <Plate group={`stops-${compact}`} />}
              <button type="button" className="stop" data-stop={stop} data-tip={compact && !(stop === "vault" && fly) ? name : undefined} title={compact ? undefined : keys}
                aria-current={current === stop ? "page" : undefined}
                aria-expanded={compact && stop === "vault" ? fly : undefined} onClick={() => go(stop)}>
                <Icon size={19} aria-hidden /><span className="name">{name}</span>
                {n > 0 && <><span className="badge" aria-hidden>{n}</span><span className="only-heard">{` ${n} findings`}</span></>}
                {stop === "backups" && alarm && <><span className="badge" aria-hidden>!</span><span className="only-heard"> Look at your backups</span></>}
              </button>
              {stop === "vault" && compact && fly && <div className="flyout"><Explorer {...props} /></div>}
              {stop === "vault" && !compact && (
                <>
                  <button type="button" className="unfold" aria-expanded={!closed} aria-label={closed ? "Open the vault explorer" : "Close the vault explorer"} onClick={() => setShut(toggled(shut, "all"))}><ChevronDown size={16} aria-hidden /></button>
                  <Fold open={!closed}><Explorer {...props} /></Fold>
                </>
              )}
            </li>
          );
        })}
      </ul>
      <button type="button" className="stop fold" data-tip={compact ? "Expand side bar" : undefined}
        onClick={() => setCompact(!compact)}>
        {compact ? <PanelLeftOpen size={19} aria-hidden /> : <PanelLeftClose size={19} aria-hidden />}<span className="name">{compact ? "Expand side bar" : "Collapse"}</span>
      </button>
    </nav>
  );
}

const toggled = (shut: ExplorerPart[], part: ExplorerPart) => (shut.includes(part) ? shut.filter((other) => other !== part) : [...shut, part]);

/** Opens and closes by height. What is closed can't be reached with the keyboard. */
function Fold({ open, children }: { open: boolean; children: ReactNode }) {
  return <div className={`unfolding ${open ? "open" : ""}`} inert={!open}><div>{children}</div></div>;
}

/** What the vault holds: shortcuts, folders as a tree, collections as labels, and categories as tiles. */
function Explorer({ current, place, browse, choose, changed, shut, setShut }: Props) {
  const [folder, setFolder] = useState<FolderView | "new" | null>(null);
  const link = (to: Place, name: string, Icon: LucideIcon, count?: number, depth = 0, edit?: FolderView) => {
    const here = current === "vault" && JSON.stringify(place) === JSON.stringify(to);
    return (
      <li key={JSON.stringify(to)} className="leaf-row" style={{ "--depth": depth } as React.CSSProperties}>
        {here && <Plate group="leaves" />}
        <button type="button" className="leaf" data-place={to.kind} aria-current={here ? "page" : undefined} onClick={() => choose(to)}>
          <Icon size={16} aria-hidden /><span className="name">{name}</span>{count !== undefined && <span className="count">{count}</span>}
        </button>
        {edit && <button type="button" className="leaf-edit" aria-label={`Edit folder ${name}`} title="Edit folder" onClick={() => setFolder(edit)}><Pencil size={14} aria-hidden /></button>}
      </li>
    );
  };
  const group = (part: ExplorerPart, name: string, kind: string, rows: ReactNode[], none: string, more?: ReactNode) => {
    const open = !shut.includes(part);
    return (
      <section className={`group ${kind}`}>
        <div className="group-head">
          <button type="button" aria-expanded={open} onClick={() => setShut(toggled(shut, part))}><ChevronRight size={14} aria-hidden /><span>{name}</span>{!open && <span className="count">{rows.length}</span>}</button>{more}
        </div>
        <Fold open={open}>{rows.length ? <ul>{rows}</ul> : <p className="muted none">{none}</p>}</Fold>
      </section>
    );
  };
  return (
    <div className="explorer">
      <ul className="shortcuts">
        {link({ kind: "all" }, "All items", Layers, browse?.counts.all)}
        {link({ kind: "favourites" }, "Favourites", Star, browse?.counts.favourites)}
        {link({ kind: "recent" }, "Recently used", Clock3)}
      </ul>
      {group("folders", "Folders", "tree", browse?.folders.map((folder) => link({ kind: "folder", value: folder.id }, folder.name, Folder, folder.count, folder.depth, folder)) ?? [], "No folders yet.",
        <button type="button" className="leaf-edit" aria-label="New folder" title="New folder" onClick={() => setFolder("new")}><FolderPlus size={15} aria-hidden /></button>)}
      {group("collections", "Collections", "labels", browse?.tags.map((tag) => link({ kind: "tag", value: tag.name }, tag.name, Tag, tag.count)) ?? [], "Tag an item to start one.")}
      {group("categories", "Categories", "kinds-in", (Object.keys(TYPES) as ItemType[]).map((type) => link({ kind: "type", value: type }, type === "custom" ? "Other" : TYPES[type].many, TYPES[type].icon, browse?.counts[type])), "")}
      <ul className="bin">{link({ kind: "trash" }, "Trash", Trash2, browse?.counts.trash)}</ul>
      {folder && (
        <FolderDialog folder={folder === "new" ? null : folder} folders={browse?.folders ?? []} parent={null} onClose={() => setFolder(null)} done={changed}
          deleted={() => choose({ kind: "all" })} />
      )}
    </div>
  );
}
