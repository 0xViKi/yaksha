import { Plus, Search } from "lucide-react";

import { WindowButtons } from "../frame";
import { Button, Fuse } from "../ui";
import { LockControl } from "./LockControl";

/** The title bar: search, the state of the vault, and the window's own buttons. Anywhere else moves the window. */
export function Bar({ ask, create, lock, lockAfter, unsaved }: { ask: () => void; create: () => void; lock: () => void; lockAfter: number | null; unsaved: boolean }) {
  return (
    <header className="titlebar" data-tauri-drag-region="deep">
      <button type="button" className="ask" title="Ctrl+K" onClick={ask}>
        <Search size={17} aria-hidden /><span>Search or run a command</span><kbd aria-hidden>Ctrl K</kbd>
      </button>
      <Button kind="primary" icon={Plus} title="Ctrl+N" onClick={create}>New item</Button>
      <LockControl lock={lock} lockAfter={lockAfter} unsaved={unsaved} />
      <WindowButtons />
      <Fuse />
    </header>
  );
}
