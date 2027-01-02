import { listen } from "@tauri-apps/api/event";
import { ArrowLeft, Dices, Gauge, HardDrive, Layers, Lock, MousePointerClick, Plus, Power, Settings as SettingsIcon, ShieldCheck, Star, Trash2, X } from "lucide-react";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";

import type { Browse } from "../bindings/Browse";
import type { Destination } from "../bindings/Destination";
import type { Health } from "../bindings/Health";
import type { ItemsMode } from "../bindings/ItemsMode";
import type { Preferences } from "../bindings/Preferences";
import type { Status } from "../bindings/Status";
import type { View } from "../bindings/View";
import type { What } from "../bindings/What";
import { useMedia, useWindowSize } from "../frame";
import { asError, call, changePreferences } from "../ipc";
import { Button, Confirm, Dialog, IconButton, Panel, useCopy, useToast } from "../ui";
import { type Actions, burnOf, ItemActions, PARTS } from "./actions";
import { Backups } from "./Backups";
import { Bar } from "./Bar";
import { type Command, CommandBar } from "./CommandBar";
import { Detail } from "./Detail";
import { Editor } from "./Editor";
import { Generator } from "./Generator";
import { Dashboard } from "./Dashboard";
import { Items, titleOf } from "./Items";
import { KINDS, Security } from "./Security";
import { type Place, Sidebar, type Stop } from "./Sidebar";
import { recent } from "./sort";
import { type Section, Settings } from "./Settings";

type Shown = { kind: "item"; id: string | null } | { kind: "edit"; id: string | null } | { kind: "settings" } | { kind: "backups" } | { kind: "generator" } | { kind: "security" } | { kind: "dashboard" };

const ALL: View = { kind: "all" };
/** How long the panels take to arrive after unlocking. */
const ARRIVAL = 900;
const NARROWEST = 68, WIDEST = 136;

export function Vault({ status, refresh }: { status: Status; refresh: () => Promise<void> }) {
  // What was just chosen counts at once, so that a second press builds on the first.
  const [chosen, setChosen] = useState<Partial<Preferences>>({});
  const saving = useRef(0);
  const preferences = { ...status.preferences, ...chosen };
  const { sidebar, views, density, list_width, widgets } = preferences;
  const [place, setPlace] = useState<Place>(ALL);
  const [text, setText] = useState("");
  const [browse, setBrowse] = useState<Browse | null>(null);
  const [shown, setShown] = useState<Shown>({ kind: "dashboard" });
  const [section, setSection] = useState<Section>("look");
  const [unsaved, setUnsaved] = useState(false);
  const [leaving, setLeaving] = useState<(() => void) | null>(null);
  const [asking, setAsking] = useState(false);
  const [changes, setChanges] = useState(0);
  /** Newest first, and only until the vault locks. */
  const [used, setUsed] = useState<string[]>([]);
  const [arriving, setArriving] = useState(true);
  const filter = useRef<HTMLInputElement>(null);
  const toast = useToast();
  const copy = useCopy();
  const { health, counted } = useHealth(changes);
  useWindowSize(null);

  const page = shown.kind === "item" || shown.kind === "edit" ? "vault" : shown.kind;
  const home = page !== "vault";
  const view = place.kind === "recent" ? ALL : place;
  const mode: ItemsMode = views[place.kind] ?? "split";
  const prefer = async (part: Partial<Preferences>) => {
    saving.current++;
    setChosen((chosen) => ({ ...chosen, ...part }));
    try {
      await changePreferences(part);
      await refresh();
    } catch (error) {
      toast(asError(error).message);
    } finally {
      if (--saving.current === 0) setChosen({});
    }
  };

  useEffect(() => {
    const timer = setTimeout(() => setArriving(false), ARRIVAL);
    return () => clearTimeout(timer);
  }, []);
  useEffect(() => {
    let current = true;
    call("browse", { query: { view: home ? ALL : view, text: home ? "" : text } }).then(
      (found) => current && setBrowse(found),
      (error) => toast(asError(error).message),
    );
    return () => {
      current = false;
    };
    // `view` is a new object each time only if the place changed.
  }, [place, home, text, changes, counted, toast]);

  // Snapshots are taken and sent beside the page.
  useEffect(() => {
    const stop = listen("backups", () => void refresh());
    void stop.then(refresh);
    return () => void stop.then((stop) => stop());
  }, [refresh]);

  /** After a save: reads the lists and the open item again. */
  const changed = useCallback(() => setChanges((n) => n + 1), []);
  // A browser saved a login.
  useEffect(() => {
    const stop = listen("items", changed);
    return () => void stop.then((stop) => stop());
  }, [changed]);

  /** Goes somewhere else, but asks first if that would lose an edit. */
  const leave = (go: () => void) => {
    if (unsaved) return setLeaving(() => go);
    go();
  };
  const show = (next: Shown) => leave(() => {
    setUnsaved(false);
    setShown(next);
  });
  /** Called after an item is moved or deleted. By then the user may have opened something else. */
  const closeItem = (id: string) =>
    setShown((shown) => (shown.kind === "item" && shown.id === id ? { kind: "item", id: null } : shown));
  const choose = (next: Place) => leave(() => {
    setUnsaved(false);
    setPlace(next);
    setText("");
    setShown({ kind: "item", id: null });
  });
  const settings = (section: Section) => {
    setSection(section);
    show({ kind: "settings" });
  };
  const lock = () => leave(() => void call("lock"));
  const quit = () => leave(() => void call("quit"));
  const use = (id: string) => setUsed((used) => [id, ...used.filter((other) => other !== id)].slice(0, 20));

  const latest = useRef<Omit<Actions, "changed">>({ open: () => {}, copy: () => {} });
  latest.current = {
    open: (id) => {
      use(id);
      show({ kind: "item", id });
    },
    copy: (id, title, what) => {
      use(id);
      void copy(`${PARTS[what].name} of “${title}”`, () => call("copy_item", { id, what }), burnOf(id, what));
    },
  };
  const actions = useMemo<Actions>(() => ({
    open: (id) => latest.current.open(id),
    copy: (id, title, what) => latest.current.copy(id, title, what),
    changed,
  }), [changed]);

  const go = (stop: Stop) => {
    if (stop === "vault") return choose(place);
    if (stop === "settings") return settings("look");
    show({ kind: stop });
  };

  /** Chosen in the tray menu, maybe before the vault was open. */
  const arrive = useRef<(destination: Destination) => void>(() => {});
  arrive.current = (destination) => {
    if (destination === "search") setAsking(true);
    else go(destination);
  };
  useEffect(() => {
    // It is given only once. A failure means that the vault just locked.
    const ask = () => call("destination").then((destination) => destination && arrive.current(destination), () => {});
    const stop = listen("destination", ask);
    void stop.then(ask);
    return () => void stop.then((stop) => stop());
  }, []);

  const commands: Command[] = [
    { name: "Lock the vault", icon: Lock, keys: "Ctrl+L", run: lock },
    { name: "New item", icon: Plus, keys: "Ctrl+N", run: () => show({ kind: "edit", id: null }) },
    { name: "Open the generator", icon: Dices, keys: "Ctrl+G", run: () => show({ kind: "generator" }) },
    { name: "Go to the dashboard", icon: Gauge, run: () => go("dashboard") },
    { name: "Open the Security Centre", icon: ShieldCheck, run: () => go("security") },
    { name: "Show all items", icon: Layers, run: () => choose(ALL) },
    { name: "Show favourites", icon: Star, run: () => choose({ kind: "favourites" }) },
    { name: "Show Trash", icon: Trash2, run: () => choose({ kind: "trash" }) },
    { name: "Open backups", icon: HardDrive, run: () => go("backups") },
    { name: "Open settings", icon: SettingsIcon, keys: "Ctrl+,", run: () => settings("look") },
    { name: "Quit Yaksha", icon: Power, keys: "Ctrl+Q", run: quit },
  ];

  /** The item that the copy keys mean: the one under the keyboard, or else the open one. */
  const meant = () => {
    const id = document.activeElement?.closest<HTMLElement>("[data-id]")?.dataset.id ?? (shown.kind === "item" ? shown.id : null);
    return browse?.rows.find((row) => row.id === id);
  };
  const onKey = useRef<(event: KeyboardEvent) => void>(() => {});
  onKey.current = (event) => {
    const dialog = !!document.querySelector("dialog[open]");
    const writing = event.target instanceof Element && event.target.matches("input:not([type=radio], [type=checkbox]), textarea, select");
    if (event.key === "Escape" && !dialog) {
      if (shown.kind === "item" && shown.id) show({ kind: "item", id: null });
      return;
    }
    if (!(event.ctrlKey || event.metaKey) || event.altKey) return;
    const key = event.key.toLowerCase();
    // Locks at once, even with unsaved changes: someone may be walking in.
    if (key === "l") {
      event.preventDefault();
      return void call("lock");
    }
    if (dialog) return;
    const copyPart = (what: What) => {
      const row = meant();
      if (row) actions.copy(row.id, row.title, what);
      else toast("Choose an item first.");
    };
    const openWebsite = () => {
      const row = meant();
      if (row) call("open_website", { id: row.id, index: 0 }).catch((error) => toast(asError(error).message));
      else toast("Choose an item first.");
    };
    const acts: Record<string, () => void> = event.shiftKey ? { u: () => copyPart("website") } : {
      k: () => setAsking(true),
      f: () => {
        if (home) choose(ALL);
        requestAnimationFrame(() => requestAnimationFrame(() => filter.current?.focus()));
      },
      n: () => show({ kind: "edit", id: null }),
      g: () => show({ kind: "generator" }),
      q: quit,
      ",": () => settings("look"),
      // While writing, or with text selected, copying means that text.
      ...(!writing && { b: () => copyPart("username"), t: () => copyPart("code"), u: openWebsite }),
      ...(!writing && !String(getSelection()) && meant() && { c: () => copyPart("password") }),
    };
    const act = acts[key];
    if (!act) return;
    event.preventDefault();
    act();
  };
  useEffect(() => {
    const listener = (event: KeyboardEvent) => onKey.current(event);
    window.addEventListener("keydown", listener);
    return () => window.removeEventListener("keydown", listener);
  }, []);

  const inItem = shown.kind === "edit" || (shown.kind === "item" && shown.id !== null);
  const empty = !!browse && browse.counts.all + browse.counts.trash === 0;
  const create = () => show({ kind: "edit", id: null });
  const compact = useMedia("(max-width: 60rem)") || sidebar === "compact";
  const recents = place.kind === "recent" && browse ? { ...browse, rows: recent(browse.rows, used, 30) } : browse;
  const findings = health ? KINDS.filter((kind) => kind !== "old").reduce((sum, kind) => sum + health[kind], 0) : 0;
  const mayList = mode === "split" || !inItem;
  return (
    <ItemActions value={actions}>
      <div className={`vault ${arriving ? "arriving" : ""} ${compact ? "narrow-side" : ""}`}>
        <Sidebar current={page} place={place} browse={browse} compact={compact} setCompact={(compact) => prefer({ sidebar: compact ? "compact" : "full" })} shut={preferences.explorer_shut} setShut={(explorer_shut) => prefer({ explorer_shut })}
          go={go} choose={choose} changed={changed} findings={findings} alarm={!!status.backup.problem} />
        <Bar ask={() => setAsking(true)} create={create} lock={lock} lockAfter={status.preferences.lock_after} unsaved={unsaved} />
        <div className="body">
          {shown.kind === "settings" ? (
            <Settings status={status} refresh={refresh} section={section} setSection={setSection} />
          ) : shown.kind === "backups" ? (
            <Backups status={status} refresh={refresh} changed={changed} />
          ) : shown.kind === "security" ? (
            <Security status={status} browse={browse} health={health} choose={choose} settings={settings} backups={() => go("backups")} />
          ) : shown.kind === "dashboard" ? (
            browse && (empty ? <Welcome create={create} /> : <Dashboard status={status} browse={browse} health={health} used={used} choose={choose} go={go} create={create} lock={lock} refresh={refresh}
              widgets={widgets} setWidgets={(widgets) => prefer({ widgets })} />)
          ) : shown.kind === "generator" ? (
            <main className="gen-page page">
              <header className="page-head"><div><h1>Password generator</h1><p className="muted">Made on this computer, and kept nowhere unless you save it.</p></div></header>
              <Panel inside="gen-inside"><Generator /></Panel>
            </main>
          ) : (
            <main className={`work ${mode} ${inItem ? "in-item" : ""} ${mayList ? "" : "beside-item"}`} style={{ "--list": `${list_width / 4}rem` } as React.CSSProperties}>
              {empty && !inItem ? <Welcome create={create} /> : (
                <Items browse={recents} view={view} title={place.kind === "recent" ? "Recently used" : titleOf(view, browse)} mode={mode} density={density} text={text} setText={setText} filterRef={filter}
                  selected={shown.id} setMode={(mode) => prefer({ views: { ...views, [place.kind]: mode } })} />
              )}
              {mode === "split" && (inItem || !empty) && <Divider width={list_width} set={(list_width) => prefer({ list_width })} />}
              {(inItem || (mode === "split" && !empty)) && (
                <Panel as="div" className="detail" inside="detail-inside" aria-label="Item">
                  {shown.kind === "item" && shown.id && (
                    <>
                      {mode !== "split" && <IconButton className="bare close" icon={X} label="Close item" onClick={() => show({ kind: "item", id: null })} />}
                      <Button className="back" kind="link" icon={ArrowLeft} onClick={() => show({ kind: "item", id: null })}>Back to the list</Button>
                    </>
                  )}
                  {shown.kind === "edit" ? (
                    <Editor key={shown.id ?? "new"} id={shown.id} view={view} folders={browse?.folders ?? []} setUnsaved={setUnsaved}
                      close={(id) => {
                        setUnsaved(false);
                        setShown({ kind: "item", id });
                        changed();
                      }}
                      cancel={() => show({ kind: "item", id: shown.id })} />
                  ) : shown.id ? (
                    <Detail key={shown.id} id={shown.id} changes={changes} folders={browse?.folders ?? []}
                      hideAfter={status.preferences.hide_secrets_after} changed={changed}
                      edit={() => show({ kind: "edit", id: shown.id })} close={closeItem} />
                  ) : (
                    <div className="empty"><MousePointerClick size={28} aria-hidden /><h2>No item selected</h2><p className="muted">Choose one from the list, or press <kbd>Ctrl K</kbd> to find it.</p></div>
                  )}
                </Panel>
              )}
            </main>
          )}
        </div>

        {asking && <CommandBar commands={commands} used={used} onClose={() => setAsking(false)} />}
        {leaving && (
          <Confirm title="Discard your changes?" text="This item has changes that aren't saved." yes="Discard" danger
            action={leaving} onClose={() => setLeaving(null)} />
        )}
        {status.older_file && <OlderFile refresh={refresh} />}
      </div>
    </ItemActions>
  );
}

/** Between list and item. Drag it, or use the arrow keys. Widths are in quarters of a rem, as the settings keep them. */
function Divider({ width, set }: { width: number; set: (width: number) => void }) {
  const line = useRef<HTMLDivElement>(null);
  const within = (width: number) => Math.round(Math.max(NARROWEST, Math.min(WIDEST, width)));
  const apply = (width: number) => line.current?.parentElement?.style.setProperty("--list", `${width / 4}rem`);
  return (
    <div ref={line} className="divider" role="separator" aria-orientation="vertical" aria-label="Width of the list" aria-valuemin={NARROWEST} aria-valuemax={WIDEST} aria-valuenow={width} tabIndex={0}
      onKeyDown={(event) => {
        const step = { ArrowLeft: -4, ArrowRight: 4 }[event.key];
        if (step) set(within(width + step));
      }}
      onPointerDown={(event) => {
        const element = event.currentTarget, rem = parseFloat(getComputedStyle(document.documentElement).fontSize), from = event.clientX;
        element.setPointerCapture(event.pointerId);
        let now = width;
        element.onpointermove = (move) => apply(now = within(width + ((move.clientX - from) / rem) * 4));
        element.onpointerup = () => {
          element.onpointermove = element.onpointerup = null;
          set(now);
        };
      }} />
  );
}

/** Counts in short pieces, so that nothing else has to wait. `counted` changes when a count is complete. */
function useHealth(changes: number) {
  const [health, setHealth] = useState<Health | null>(null);
  const [counted, setCounted] = useState(0);
  useEffect(() => {
    let current = true;
    void (async () => {
      for (;;) {
        const next = await call("health").catch(() => null);
        if (!current || !next) return;
        setHealth(next);
        if (next.checked >= next.total_items) return setCounted((n) => n + 1);
        await new Promise((done) => setTimeout(done, 10));
      }
    })();
    return () => {
      current = false;
    };
  }, [changes]);
  return { health, counted };
}

function Welcome({ create }: { create: () => void }) {
  return (
    <Panel as="main" className="empty-vault">
      <div className="empty">
        <h1>Your vault is ready</h1>
        <p>Add your first item. Use made-up passwords until Yaksha has been checked.</p>
        <Button kind="primary" icon={Plus} onClick={create}>Add an item</Button>
      </div>
    </Panel>
  );
}

function OlderFile({ refresh }: { refresh: () => Promise<void> }) {
  const accept = async () => {
    await call("accept_older_file");
    await refresh();
  };
  return (
    <Dialog title="This vault file is older than expected" onClose={() => void call("lock")}>
      <p>
        You used a newer version of this vault on this computer. Someone or something replaced the file with an older copy, so
        recent changes may be missing. This can happen after restoring a whole folder or computer.
      </p>
      <footer>
        <Button onClick={() => void call("lock")}>Lock it</Button>
        <Button kind="primary" onClick={() => void accept()}>Use it anyway</Button>
      </footer>
    </Dialog>
  );
}
