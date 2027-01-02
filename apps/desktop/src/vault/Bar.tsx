import { Plus, Search } from "lucide-react";

import type { Row } from "../bindings/Row";
import { WindowButtons } from "../frame";
import { Button, Fuse, Panel } from "../ui";
import { CopyButtons } from "./actions";
import { LockControl } from "./LockControl";

/** The state of the vault, the way to everything, and the window's own buttons. */
export function Bar(
  { item, ask, create, lock, lockAfter, unsaved }: {
    /** The open item, for the copy buttons. */
    item: Row | undefined;
    ask: () => void;
    create: () => void;
    lock: () => void;
    /** Seconds without use until the vault locks by itself. */
    lockAfter: number | null;
    unsaved: boolean;
  },
) {
  return (
    <Panel as="header" className="bar" inside="bar-inside" data-tauri-drag-region="deep">
      <LockControl lock={lock} lockAfter={lockAfter} unsaved={unsaved} />
      <button type="button" className="ask" title="Ctrl+K" onClick={ask}>
        <Search size={19} aria-hidden /><span>Find or do anything</span><kbd aria-hidden>Ctrl K</kbd>
      </button>
      {item && <CopyButtons row={item} bar />}
      <Button icon={Plus} title="Ctrl+N" onClick={create}>New</Button>
      <WindowButtons />
      <Fuse />
    </Panel>
  );
}
