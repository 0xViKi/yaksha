import { Camera, Check as Tick, Copy, Dices, EyeOff, GripVertical, Lock, type LucideIcon, MoveLeft, MoveRight, Plus, RefreshCw, RotateCcw, Scaling, SlidersHorizontal, TriangleAlert } from "lucide-react";
import { type ReactNode, useEffect, useState } from "react";

import type { Browse } from "../bindings/Browse";
import type { Generated } from "../bindings/Generated";
import type { GeneratorOptions } from "../bindings/GeneratorOptions";
import type { Health } from "../bindings/Health";
import type { Row } from "../bindings/Row";
import type { Status } from "../bindings/Status";
import type { Widget } from "../bindings/Widget";
import type { WidgetKind } from "../bindings/WidgetKind";
import { count } from "../format";
import { call } from "../ipc";
import { useGlide } from "../motion";
import { Button, IconButton, Panel, useBurning, useCopy, useToast } from "../ui";
import { CopyButtons, OpenButton } from "./actions";
import { HealthBar, KINDS, Timeline, TROUBLES, useEvents } from "./Security";
import { Letters } from "./Generator";
import { recent } from "./sort";
import type { Place, Stop } from "./Sidebar";
import { type ItemType, TYPES } from "./types";

type Widgets = Widget[];
const NAMES: Record<WidgetKind, string> = {
  health: "Password health", quick: "Quick actions", recent: "Used recently", favourites: "Favourites", activity: "Recent activity", generator: "New passwords", summary: "In this vault",
};
const USUAL: Widgets = [
  { id: "health", size: 2 }, { id: "quick", size: 1 }, { id: "recent", size: 2 }, { id: "favourites", size: 1 }, { id: "activity", size: 2 }, { id: "generator", size: 1 },
];

type Props = {
  status: Status;
  browse: Browse;
  health: Health | null;
  used: string[];
  choose: (place: Place) => void;
  go: (stop: Stop) => void;
  create: () => void;
  lock: () => void;
  refresh: () => Promise<void>;
  widgets: Widgets;
  setWidgets: (widgets: Widgets) => void;
};

export function Dashboard(props: Props) {
  const { status, health, browse, widgets, go, choose } = props;
  const { grid, before } = useGlide(widgets);
  const setWidgets = (next: Widgets) => {
    before();
    props.setWidgets(next);
  };
  const [editing, setEditing] = useState(false);
  const [again, setAgain] = useState(0);
  const [held, setHeld] = useState<WidgetKind | null>(null);
  const hidden = (Object.keys(NAMES) as WidgetKind[]).filter((id) => !widgets.some((widget) => widget.id === id));
  const move = (id: WidgetKind, to: number) => {
    const from = widgets.findIndex((widget) => widget.id === id);
    if (from < 0 || to < 0 || to >= widgets.length || from === to) return;
    const next = widgets.toSpliced(from, 1);
    next.splice(to, 0, widgets[from]!);
    setWidgets(next);
  };
  const notices: [string, string, () => void][] = [
    ...(status.backup.problem ? [["Look at your backups", status.backup.problem, () => go("backups")] as [string, string, () => void]] : []),
    ...(health?.weak ? [[TROUBLES.weak.text(health.weak), "Easy to guess. Change these first.", () => go("security")] as [string, string, () => void]] : []),
  ];
  return (
    <main className={`dashboard page ${editing ? "editing" : ""}`}>
      <header className="page-head">
        <div><h1>Dashboard</h1><p className="muted">{status.vaults[status.current]?.name}, {count(browse.counts.all, "item")}</p></div>
        {editing && <Button kind="link" icon={RotateCcw} onClick={() => setWidgets(USUAL)}>Reset layout</Button>}
        <Button icon={editing ? Tick : SlidersHorizontal} kind={editing ? "primary" : "plain"} onClick={() => setEditing(!editing)}>{editing ? "Done" : "Customise"}</Button>
      </header>
      {/* Not a widget, so that it can't be hidden. */}
      {notices.map(([title, text, act]) => (
        <div key={title} className="notice" role="status"><TriangleAlert size={19} aria-hidden /><p><strong>{title}.</strong> {text}</p><Button onClick={act}>Review</Button></div>
      ))}
      <div ref={grid} className="widgets">
        {widgets.map(({ id, size }, i) => (
          <Panel key={id} className={`widget size-${size} ${held === id ? "held" : ""}`} aria-label={NAMES[id]} {...(editing && {
            draggable: true, onDragStart: (event: React.DragEvent) => {
              event.dataTransfer.effectAllowed = "move";
              setHeld(id);
            }, onDragEnd: () => setHeld(null), onDragOver: (event: React.DragEvent) => event.preventDefault(), onDragEnter: () => held && held !== id && move(held, i),
          })}>
            <div className="widget-head">
              {editing && <GripVertical size={17} className="muted" aria-hidden />}
              <h2>{NAMES[id]}</h2>
              {editing ? (
                <div className="widget-tools">
                  <IconButton className="bare" icon={MoveLeft} label={`Move ${NAMES[id]} back`} disabled={i === 0} onClick={() => move(id, i - 1)} />
                  <IconButton className="bare" icon={MoveRight} label={`Move ${NAMES[id]} forward`} disabled={i === widgets.length - 1} onClick={() => move(id, i + 1)} />
                  <IconButton className="bare" icon={Scaling} label={`Change the width of ${NAMES[id]}`} onClick={() => setWidgets(widgets.map((widget) => (widget.id === id ? { id, size: size % 3 + 1 } : widget)))} />
                  <IconButton className="bare" icon={EyeOff} label={`Hide ${NAMES[id]}`} onClick={() => setWidgets(widgets.filter((widget) => widget.id !== id))} />
                </div>
              ) : more(id)}
            </div>
            <div className="widget-body" inert={editing}>{body(id)}</div>
          </Panel>
        ))}
      </div>
      {editing && hidden.length > 0 && (
        <div className="hidden-widgets"><h2>Hidden</h2>{hidden.map((id) => <Button key={id} icon={Plus} onClick={() => setWidgets([...widgets, { id, size: 1 }])}>{NAMES[id]}</Button>)}</div>
      )}
    </main>
  );

  function more(id: WidgetKind): ReactNode {
    const link = (name: string, act: () => void) => <Button kind="link" onClick={act}>{name}</Button>;
    if (id === "health") return link("Security Centre", () => go("security"));
    if (id === "favourites") return link("See all", () => choose({ kind: "favourites" }));
    if (id === "recent") return link("See all", () => choose({ kind: "recent" }));
    if (id === "generator") return <><IconButton className="bare" icon={RefreshCw} label="Make three others" onClick={() => setAgain(again + 1)} />{link("More", () => go("generator"))}</>;
    return null;
  }
  function body(id: WidgetKind): ReactNode {
    switch (id) {
      case "health": return <HealthWidget {...props} />;
      case "quick": return <Quick {...props} />;
      case "recent": return <Rows rows={recent(browse.rows, props.used, 5)} none="Nothing yet." />;
      case "favourites": return <Rows rows={browse.rows.filter((row) => row.favourite).slice(0, 5)} none="Press the star of an item to keep it here." />;
      case "activity": return <Activity {...props} />;
      case "generator": return <Short again={again} />;
      default: return (
        <ul className="tallies kinds-of">
          {(Object.keys(TYPES) as ItemType[]).map((type) => {
            const { many, icon: Icon } = TYPES[type];
            return <li key={type}><Icon size={17} aria-hidden /><button type="button" onClick={() => choose({ kind: "type", value: type })}>{many}</button><b>{browse.counts[type]}</b></li>;
          })}
        </ul>
      );
    }
  }
}

function Rows({ rows, none }: { rows: Row[]; none: string }) {
  if (!rows.length) return <p className="muted">{none}</p>;
  return <ul className="plain-rows">{rows.map((row) => <li key={row.id} className="row" data-id={row.id}><OpenButton row={row} /><CopyButtons row={row} parts={["username", "password"]} /></li>)}</ul>;
}

function HealthWidget({ health, choose }: Props) {
  return (
    <div className="health-widget">
      <p className="figure"><b>{health?.good ?? 0}</b><span>of {health?.total ?? 0} passwords<br />have no finding</span></p>
      <div>
        <HealthBar health={health} />
        <ul className="legend">
          {KINDS.map((kind) => <li key={kind} data-kind={kind}><i className={`dot ${kind}`} /><button type="button" disabled={!health?.[kind]} onClick={() => choose({ kind })}>{`${health?.[kind] ?? 0} ${TROUBLES[kind].name.toLowerCase()}`}</button></li>)}
        </ul>
      </div>
    </div>
  );
}

function Quick({ create, go, lock, refresh }: Props) {
  const toast = useToast();
  const acts: [string, LucideIcon, string, () => void][] = [
    ["New item", Plus, "Ctrl N", create], ["Take a snapshot", Camera, "", () => void call("take_snapshot", { note: "" }).then(() => {
      toast("Snapshot taken.");
      return refresh();
    })],
    ["Password generator", Dices, "Ctrl G", () => go("generator")], ["Lock the vault", Lock, "Ctrl L", lock],
  ];
  return <ul className="quick">{acts.map(([name, Icon, keys, act]) => <li key={name}><button type="button" onClick={act}><Icon size={18} aria-hidden /><span>{name}</span>{keys && <kbd>{keys}</kbd>}</button></li>)}</ul>;
}

const Activity = ({ browse, status }: Props) => <Timeline events={useEvents(browse.rows, status.backup.last)} most={5} />;

/** Characters that are easy to take for one another. */
/** Three ways to be strong: for a browser to fill, to remember, and to type on another device. */
const SHORT: [string, string, GeneratorOptions][] = [
  ["Strongest", "20 characters", { mode: "characters", length: 20, groups: ["lower", "upper", "digits", "symbols"], own: "", never: "", look: false, every: true }],
  ["Easy to remember", "6 words", { mode: "words", words: 6, own: [], separator: "-", letters: "lower", number: false }],
  ["Easy to type", "No look-alikes", { mode: "characters", length: 18, groups: ["lower", "digits"], own: "", never: "", look: true, every: true }],
];
function Short({ again }: { again: number }) {
  const [made, setMade] = useState<Generated[]>([]);
  const copy = useCopy();
  const burning = useBurning();
  useEffect(() => void Promise.all(SHORT.map(([, , options]) => call("generate", { options }))).then(setMade, () => {}), [again]);
  return (
    <ul className="three">
      {SHORT.map(([name, about], i) => {
        const copied = burning === `short-${i}`;
        const text = made[i]?.text ?? "";
        return (
          <li key={name}>
            <p><strong>{name}</strong><small>{about}</small><small className="bits">{made[i]?.bits ?? 0} bits</small></p>
            <output key={text} className="secret" aria-label={name}><Letters text={text} plain={i === 1} /></output>
            <IconButton className={`bare ${copied ? "done" : ""}`} icon={copied ? Tick : Copy} label={copied ? "Copied" : `Copy, ${name.toLowerCase()}`} disabled={!text} onClick={() => copy("Password", () => call("copy_text", { text }), `short-${i}`)} />
          </li>
        );
      })}
    </ul>
  );
}
