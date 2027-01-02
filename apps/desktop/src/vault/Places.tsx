import { Folder, FolderPlus, type LucideIcon, Pencil, Tag, X } from "lucide-react";
import { useState } from "react";

import type { Browse } from "../bindings/Browse";
import type { FolderView } from "../bindings/FolderView";
import type { View } from "../bindings/View";
import { call } from "../ipc";
import { Button, Dialog, Form, IconButton, Message, Panel, Select, TextField, useAction } from "../ui";
import { type ItemType, sameView, TYPES } from "./types";

/** Kinds of items, folders and tags. It slides out beside the rail. */
export function Places(
  { browse, view, choose, changed, close }: {
    browse: Browse | null;
    view: View | null;
    choose: (view: View) => void;
    changed: () => void;
    close: () => void;
  },
) {
  const [folder, setFolder] = useState<FolderView | "new" | null>(null);
  const link = (to: View, name: string, icon: LucideIcon, count?: number, depth = 0) => (
    <NavLink key={JSON.stringify(to)} name={name} icon={icon} count={count} depth={depth}
      current={!!view && sameView(view, to)} go={() => choose(to)} />
  );
  return (
    <Panel as="nav" className="places" aria-label="Folders" inside="places-inside">
      <div className="heading">
        <h2>Folders</h2>
        {view?.kind === "folder" && (
          <IconButton className="bare" icon={Pencil} label="Edit folder"
            onClick={() => setFolder(browse?.folders.find((folder) => folder.id === view.value) ?? null)} />
        )}
        <IconButton className="bare" icon={FolderPlus} label="New folder" onClick={() => setFolder("new")} />
        <IconButton className="bare" icon={X} label="Close folders" onClick={close} />
      </div>
      <ul>
        {browse?.folders.map((folder) =>
          link({ kind: "folder", value: folder.id }, folder.name, Folder, folder.count, folder.depth))}
      </ul>
      {browse?.folders.length === 0 && <p className="muted none">No folders yet.</p>}

      {!!browse?.tags.length && (
        <>
          <div className="heading"><h2>Tags</h2></div>
          <ul>{browse.tags.map((tag) => link({ kind: "tag", value: tag.name }, tag.name, Tag, tag.count))}</ul>
        </>
      )}

      <div className="heading"><h2>Kinds</h2></div>
      <ul>
        {(Object.keys(TYPES) as ItemType[]).map((type) =>
          link({ kind: "type", value: type }, TYPES[type].many, TYPES[type].icon, browse?.counts[type]))}
      </ul>
      {folder && (
        <FolderDialog folder={folder === "new" ? null : folder} folders={browse?.folders ?? []}
          parent={view?.kind === "folder" ? view.value : null} onClose={() => setFolder(null)} done={changed}
          deleted={() => choose({ kind: "all" })} />
      )}
    </Panel>
  );
}

function NavLink(
  { name, icon: Icon, count, depth, current, go }: {
    name: string;
    icon: LucideIcon;
    count?: number;
    depth: number;
    current: boolean;
    go: () => void;
  },
) {
  return (
    <li>
      <button type="button" className={`nav-link depth-${Math.min(depth, 4)}`} aria-current={current ? "page" : undefined} onClick={go}>
        <Icon size={20} aria-hidden />
        <span className="name">{name}</span>
        <span className="count">{count}</span>
      </button>
    </li>
  );
}

export function FolderDialog(
  { folder, folders, parent, onClose, done, deleted }: {
    folder: FolderView | null;
    folders: FolderView[];
    parent: string | null;
    onClose: () => void;
    done: () => void;
    deleted: () => void;
  },
) {
  const [name, setName] = useState(folder?.name ?? "");
  const [inside, setInside] = useState(parent ?? "");
  const { run, busy, errorMessage } = useAction();
  const finish = (action: () => Promise<unknown>) => run(async () => {
    await action();
    done();
    onClose();
  });
  return (
    <Dialog title={folder ? "Edit folder" : "New folder"} onClose={onClose}>
      <Form onSubmit={() => finish(() =>
        folder ? call("rename_folder", { id: folder.id, name }) : call("create_folder", { name, parent: inside || null }))}>
        <TextField label="Name" value={name} maxLength={60} autoFocus onChange={(event) => setName(event.target.value)} />
        {!folder && !!folders.length && (
          <Select label="Inside" value={inside} onChange={setInside} options={folderOptions(folders, "No folder")} />
        )}
        {errorMessage}
        {folder && <Message kind="info">If you delete this folder, its items move to the folder above.</Message>}
        <footer>
          {folder && (
            <Button kind="danger" busy={busy} onClick={() => finish(async () => {
              await call("delete_folder", { id: folder.id });
              deleted();
            })}>Delete folder</Button>
          )}
          <Button kind="primary" type="submit" busy={busy} disabled={!name.trim()}>{folder ? "Save" : "Create"}</Button>
        </footer>
      </Form>
    </Dialog>
  );
}

/** Folders for a select box. Inner ones show where they are. */
export function folderOptions(folders: FolderView[], none: string): [string, string][] {
  const path = (folder: FolderView): string => {
    const parent = folders.find((other) => other.id === folder.parent);
    return parent ? `${path(parent)} / ${folder.name}` : folder.name;
  };
  return [["", none], ...folders.map((folder): [string, string] => [folder.id, path(folder)])];
}
