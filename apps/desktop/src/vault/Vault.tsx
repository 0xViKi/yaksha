import { listen } from "@tauri-apps/api/event";
import { ArrowLeft, Lock, LockOpen, Menu, Settings as SettingsIcon, WandSparkles } from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";

import type { Browse } from "../bindings/Browse";
import type { Status } from "../bindings/Status";
import type { View } from "../bindings/View";
import { duration } from "../format";
import { asError, call } from "../ipc";
import { Button, Confirm, Dialog, IconButton, useToast } from "../ui";
import { Detail } from "./Detail";
import { Editor } from "./Editor";
import { Generator } from "./Generator";
import { ItemList } from "./ItemList";
import { Settings } from "./Settings";
import { Sidebar } from "./Sidebar";
import { sameView } from "./types";

type Clock = { locks_in: number | null; backup_problem: string | null };
type Panel = { kind: "item"; id: string | null } | { kind: "edit"; id: string | null } | { kind: "settings" };

/** Seconds before locking at which the warning appears. */
const WARN_AT = 30;

export function Vault({ status, refresh }: { status: Status; refresh: () => Promise<void> }) {
  const [view, setView] = useState<View>({ kind: "all" });
  const [text, setText] = useState("");
  const [browse, setBrowse] = useState<Browse | null>(null);
  const [panel, setPanel] = useState<Panel>({ kind: "item", id: null });
  const [unsaved, setUnsaved] = useState(false);
  const [leaving, setLeaving] = useState<(() => void) | null>(null);
  const [generating, setGenerating] = useState(false);
  const [menu, setMenu] = useState(false);
  const [changes, setChanges] = useState(0);
  const search = useRef<HTMLInputElement>(null);
  const toast = useToast();

  useEffect(() => {
    let current = true;
    call("browse", { query: { view, text } }).then(
      (found) => current && setBrowse(found),
      (error) => toast(asError(error).message),
    );
    return () => {
      current = false;
    };
  }, [view, text, changes, toast]);

  /** After a save: reads the lists and the open item again. */
  const changed = useCallback(() => setChanges((n) => n + 1), []);

  /** Goes somewhere else, but asks first if that would lose an edit. */
  const leave = (go: () => void) => {
    if (unsaved) return setLeaving(() => go);
    go();
  };
  const show = (next: Panel) => leave(() => {
    setUnsaved(false);
    setPanel(next);
    setMenu(false);
  });
  /** Called after an item is moved or deleted. By then the user may have opened something else. */
  const closeItem = (id: string) =>
    setPanel((panel) => (panel.kind === "item" && panel.id === id ? { kind: "item", id: null } : panel));
  const choose = (next: View) => leave(() => {
    setUnsaved(false);
    setView(next);
    setPanel((panel) => (sameView(next, view) && panel.kind === "item" ? panel : { kind: "item", id: null }));
    setMenu(false);
  });
  const lock = () => leave(() => void call("lock"));

  const shortcut = useRef<(event: KeyboardEvent) => void>(() => {});
  shortcut.current = (event) => {
    if (!(event.ctrlKey || event.metaKey) || event.altKey || event.shiftKey) return;
    if (document.querySelector("dialog[open]") && event.key !== "l") return;
    const actions: Record<string, () => void> = {
      k: () => {
        if (panel.kind === "settings") show({ kind: "item", id: null });
        requestAnimationFrame(() => search.current?.focus());
      },
      n: () => show({ kind: "edit", id: null }),
      g: () => setGenerating(true),
      ",": () => show({ kind: "settings" }),
      // Locks at once, even with unsaved changes: someone may be walking in.
      l: () => void call("lock"),
    };
    const action = actions[event.key.toLowerCase()];
    if (!action) return;
    event.preventDefault();
    action();
  };
  useEffect(() => {
    const listener = (event: KeyboardEvent) => shortcut.current(event);
    window.addEventListener("keydown", listener);
    return () => window.removeEventListener("keydown", listener);
  }, []);

  const inItem = panel.kind === "edit" || (panel.kind === "item" && panel.id !== null);
  return (
    <div className="vault">
      <header className="glass bar">
        <IconButton className="menu-button" icon={Menu} label="Menu" aria-expanded={menu} onClick={() => setMenu(!menu)} />
        <span className="status-unlocked"><LockOpen size={18} aria-hidden />Vault unlocked</span>
        <LockClock refresh={refresh} unsaved={unsaved} shownProblem={status.backup.problem} />
        <IconButton icon={WandSparkles} label="Password generator (Ctrl+G)" onClick={() => setGenerating(true)} />
        <IconButton icon={SettingsIcon} label="Settings (Ctrl+,)" aria-pressed={panel.kind === "settings"}
          onClick={() => show(panel.kind === "settings" ? { kind: "item", id: null } : { kind: "settings" })} />
        <Button icon={Lock} title="Ctrl+L" onClick={lock}>Lock now</Button>
      </header>

      <div className={`panes ${menu ? "menu-open" : ""} ${inItem ? "in-item" : ""} ${panel.kind === "settings" ? "in-settings" : ""}`}>
        <Sidebar browse={browse} status={status} view={panel.kind === "settings" ? null : view} choose={choose}
          changed={changed} openSettings={() => show({ kind: "settings" })} />
        {panel.kind === "settings" ? (
          <Settings status={status} refresh={refresh} />
        ) : (
          <>
            <ItemList browse={browse} view={view} text={text} setText={setText} searchRef={search}
              selected={panel.id} select={(id) => show({ kind: "item", id })} create={() => show({ kind: "edit", id: null })} />
            <main className="glass pane detail" aria-label="Item">
              {inItem && (
                <Button className="back" kind="link" icon={ArrowLeft} onClick={() => show({ kind: "item", id: null })}>
                  Back to the list
                </Button>
              )}
              {panel.kind === "edit" ? (
                <Editor key={panel.id ?? "new"} id={panel.id} view={view} folders={browse?.folders ?? []} setUnsaved={setUnsaved}
                  close={(id) => {
                    setUnsaved(false);
                    setPanel({ kind: "item", id });
                    changed();
                  }}
                  cancel={() => show({ kind: "item", id: panel.id })} />
              ) : panel.id ? (
                <Detail key={panel.id} id={panel.id} changes={changes} folders={browse?.folders ?? []}
                  hideAfter={status.preferences.hide_secrets_after} changed={changed}
                  edit={() => show({ kind: "edit", id: panel.id })} close={closeItem} />
              ) : (
                <Empty browse={browse} create={() => show({ kind: "edit", id: null })} />
              )}
            </main>
          </>
        )}
      </div>

      {generating && <Dialog title="Password generator" onClose={() => setGenerating(false)}><Generator /></Dialog>}
      {leaving && (
        <Confirm title="Discard your changes?" text="This item has changes that aren't saved." yes="Discard" danger
          action={leaving} onClose={() => setLeaving(null)} />
      )}
      {status.older_file && <OlderFile refresh={refresh} />}
    </div>
  );
}

function Empty({ browse, create }: { browse: Browse | null; create: () => void }) {
  if (!browse) return null;
  const none = browse.counts.all + browse.counts.trash === 0;
  return (
    <div className="empty">
      <h1>{none ? "Your vault is ready" : "No item selected"}</h1>
      <p>{none ? "Add your first item. Use made-up passwords until Yaksha has been checked." : "Choose one from the list, or press Ctrl+K to search."}</p>
      {none && <Button kind="primary" onClick={create}>Add an item</Button>}
    </div>
  );
}

/** Its own component, so that the rest is not drawn again every second. */
function LockClock(
  { refresh, unsaved, shownProblem }: { refresh: () => Promise<void>; unsaved: boolean; shownProblem: string | null },
) {
  const [clock, setClock] = useState<Clock | null>(null);
  useEffect(() => {
    const stop = listen<Clock>("clock", (event) => setClock(event.payload));
    return () => void stop.then((stop) => stop());
  }, []);
  const problem = clock?.backup_problem;
  useEffect(() => {
    if (problem !== undefined && problem !== shownProblem) void refresh();
  }, [problem, shownProblem, refresh]);

  const left = clock?.locks_in;
  const soon = typeof left === "number" && left <= WARN_AT;
  return (
    <span className={`clock ${soon ? "soon" : ""}`}>
      {left === null && "Locks with your computer"}
      {typeof left === "number" && `Locks by itself in ${duration(left)}`}
      {/* Read aloud once, not every second. */}
      <span className="only-heard" role="alert">
        {soon && `The vault locks soon.${unsaved ? " You have unsaved changes." : ""}`}
      </span>
      {soon && unsaved && <strong> Save your changes</strong>}
    </span>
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
