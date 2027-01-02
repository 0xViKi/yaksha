import { listen } from "@tauri-apps/api/event";
import { ArrowLeft, Dices, HardDrive, House, Layers, Lock, Plus, Power, Settings as SettingsIcon, Star, Trash2, X } from "lucide-react";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";

import type { Browse } from "../bindings/Browse";
import type { Health } from "../bindings/Health";
import type { Status } from "../bindings/Status";
import type { View } from "../bindings/View";
import type { What } from "../bindings/What";
import { useWindowSize } from "../frame";
import { asError, call, changePreferences } from "../ipc";
import { Button, Confirm, Dialog, IconButton, Panel, useCopy, useToast } from "../ui";
import { type Actions, burnOf, ItemActions, PARTS } from "./actions";
import { Backups } from "./Backups";
import { Bar } from "./Bar";
import { type Command, CommandBar } from "./CommandBar";
import { Detail } from "./Detail";
import { Editor } from "./Editor";
import { Generator } from "./Generator";
import { Hub } from "./Hub";
import { Items } from "./Items";
import { Places } from "./Places";
import { Rail, type Stop } from "./Rail";
import { type Section, Settings } from "./Settings";
import { sameView } from "./types";

type Shown = { kind: "item"; id: string | null } | { kind: "edit"; id: string | null } | { kind: "settings" } | { kind: "backups" };
/** The hub has a first page of its own. */
type Place = View | { kind: "home" };

const ALL: View = { kind: "all" };
/** How long the panels take to arrive after unlocking. */
const ARRIVAL = 900;

export function Vault({ status, refresh }: { status: Status; refresh: () => Promise<void> }) {
  const { layout, hub_list } = status.preferences;
  const [place, setPlace] = useState<Place>(() => (layout === "hub" ? { kind: "home" } : ALL));
  const [text, setText] = useState("");
  const [browse, setBrowse] = useState<Browse | null>(null);
  const [shown, setShown] = useState<Shown>({ kind: "item", id: null });
  const [section, setSection] = useState<Section>("look");
  const [unsaved, setUnsaved] = useState(false);
  const [leaving, setLeaving] = useState<(() => void) | null>(null);
  const [overlay, setOverlay] = useState<"generator" | "commands" | null>(null);
  const [places, setPlaces] = useState(false);
  const [changes, setChanges] = useState(0);
  /** Newest first, and only until the vault locks. */
  const [used, setUsed] = useState<string[]>([]);
  const [arriving, setArriving] = useState(true);
  const filter = useRef<HTMLInputElement>(null);
  const toast = useToast();
  const copy = useCopy();
  const { health, counted } = useHealth(changes);
  useWindowSize(null);

  const home = layout === "hub" && place.kind === "home";
  const view = place.kind === "home" ? ALL : place;
  const mode = layout === "hub" ? hub_list : layout;

  useEffect(() => {
    const timer = setTimeout(() => setArriving(false), ARRIVAL);
    return () => clearTimeout(timer);
  }, []);
  useEffect(() => {
    let current = true;
    call("browse", { query: { view, text: home ? "" : text } }).then(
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
    setPlaces(false);
  });
  /** Called after an item is moved or deleted. By then the user may have opened something else. */
  const closeItem = (id: string) =>
    setShown((shown) => (shown.kind === "item" && shown.id === id ? { kind: "item", id: null } : shown));
  const choose = (next: Place) => leave(() => {
    setUnsaved(false);
    setPlace(next);
    setText("");
    setShown((shown) => (next.kind !== "home" && place.kind !== "home" && sameView(next, place) && shown.kind === "item"
      ? shown
      : { kind: "item", id: null }));
    setPlaces(false);
  });
  const settings = (section: Section) => {
    setSection(section);
    show({ kind: "settings" });
  };
  const lock = () => leave(() => void call("lock"));
  const quit = () => leave(() => void call("quit"));
  const use = (id: string) => setUsed((used) => [id, ...used.filter((other) => other !== id)].slice(0, 20));

  const latest = useRef<Actions>({ open: () => {}, copy: () => {} });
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
  }), []);

  const go = (stop: Stop) => {
    switch (stop) {
      case "places": return setPlaces(!places);
      case "generator": return setOverlay("generator");
      case "backups": return show({ kind: "backups" });
      case "settings": return shown.kind === "settings" ? show({ kind: "item", id: null }) : settings("look");
      default: return choose({ kind: stop });
    }
  };
  const here: Stop | null = shown.kind === "settings" || shown.kind === "backups"
    ? shown.kind
    : place.kind === "home" || place.kind === "all" || place.kind === "favourites" || place.kind === "trash"
    ? place.kind
    : ["folder", "tag", "type"].includes(place.kind)
    ? "places"
    : null;

  const commands: Command[] = [
    { name: "Lock the vault", icon: Lock, keys: "Ctrl+L", run: lock },
    { name: "New item", icon: Plus, keys: "Ctrl+N", run: () => show({ kind: "edit", id: null }) },
    { name: "Open the generator", icon: Dices, keys: "Ctrl+G", run: () => setOverlay("generator") },
    ...(layout === "hub" ? [{ name: "Go home", icon: House, run: () => go("home") }] : []),
    { name: "Show all items", icon: Layers, run: () => go("all") },
    { name: "Show favourites", icon: Star, run: () => go("favourites") },
    { name: "Show Trash", icon: Trash2, run: () => go("trash") },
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
      if (places) setPlaces(false);
      else if (shown.kind === "item" && shown.id) show({ kind: "item", id: null });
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
      k: () => setOverlay("commands"),
      f: () => {
        if (home || shown.kind === "settings" || shown.kind === "backups") choose(ALL);
        requestAnimationFrame(() => requestAnimationFrame(() => filter.current?.focus()));
      },
      n: () => show({ kind: "edit", id: null }),
      g: () => setOverlay("generator"),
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
  const openItem = shown.kind === "item" ? browse?.rows.find((row) => row.id === shown.id) : undefined;
  const empty = !!browse && browse.counts.all + browse.counts.trash === 0;
  const create = () => show({ kind: "edit", id: null });
  return (
    <ItemActions value={actions}>
      <div className={`vault ${arriving ? "arriving" : ""}`} data-tauri-drag-region>
        {arriving && <i className="ring" aria-hidden />}
        <Rail current={here} home={layout === "hub"} placesOpen={places} go={go} alarm={!!status.backup.problem} />
        <Bar item={openItem} ask={() => setOverlay("commands")} create={create} lock={lock}
          lockAfter={status.preferences.lock_after} unsaved={unsaved} />
        <div className="body">
          {places && <Places browse={browse} view={place.kind === "home" ? null : place} choose={choose} changed={changed} close={() => setPlaces(false)} />}
          {shown.kind === "settings" ? (
            <Settings status={status} refresh={refresh} section={section} setSection={setSection} />
          ) : shown.kind === "backups" ? (
            <Backups status={status} refresh={refresh} changed={changed} />
          ) : (
            <main className={`work ${home ? "home" : mode} ${inItem ? "in-item" : ""} ${shown.kind === "edit" ? "editing" : ""} set`}>
              {empty && !inItem ? <Welcome create={create} /> : home
                ? browse && <Hub browse={browse} status={status} health={health} used={used} choose={choose} openBackups={() => go("backups")} refresh={refresh} />
                : (
                  <Items browse={browse} view={view} mode={mode} text={text} setText={setText} filterRef={filter}
                    selected={shown.id} hubList={layout === "hub" ? {
                      value: hub_list,
                      change: (hub_list) => void changePreferences({ hub_list })
                        .then(refresh, (error) => toast(asError(error).message)),
                    } : undefined} />
                )}
              {(inItem || (mode === "focus" && !home && !empty)) && (
                <Panel className="detail" inside="detail-inside" aria-label="Item">
                  {shown.kind === "item" && shown.id && (
                    <>
                      <IconButton className="bare close" icon={X} label="Close item" onClick={() => show({ kind: "item", id: null })} />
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
                    <div className="empty"><h1>No item selected</h1><p className="muted">Choose one from the list, or press Ctrl+K to find it.</p></div>
                  )}
                </Panel>
              )}
            </main>
          )}
        </div>

        {overlay === "commands" && <CommandBar commands={commands} used={used} onClose={() => setOverlay(null)} />}
        {overlay === "generator" && <Dialog title="Generator" onClose={() => setOverlay(null)}><Generator /></Dialog>}
        {leaving && (
          <Confirm title="Discard your changes?" text="This item has changes that aren't saved." yes="Discard" danger
            action={leaving} onClose={() => setLeaving(null)} />
        )}
        {status.older_file && <OlderFile refresh={refresh} />}
      </div>
    </ItemActions>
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
    <Panel className="empty-vault">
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
