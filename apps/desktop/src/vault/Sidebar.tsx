import { Folder, FolderPlus, HardDrive, Layers, type LucideIcon, Pencil, Star, Tag, Trash2, TriangleAlert } from "lucide-react";
import { useState } from "react";

import type { Browse } from "../bindings/Browse";
import type { FolderView } from "../bindings/FolderView";
import type { Status } from "../bindings/Status";
import type { View } from "../bindings/View";
import { ago } from "../format";
import { call } from "../ipc";
import { Logo } from "../Logo";
import { Button, Dialog, Form, IconButton, Message, Select, TextField, useAction } from "../ui";
import { type ItemType, sameView, TYPES } from "./types";

export function Sidebar(
  { browse, status, view, choose, changed, openSettings }: {
    browse: Browse | null;
    status: Status;
    view: View | null;
    choose: (view: View) => void;
    changed: () => void;
    openSettings: () => void;
  },
) {
  const [folder, setFolder] = useState<FolderView | "new" | null>(null);
  const counts = browse?.counts;
  const link = (to: View, name: string, icon: LucideIcon, count?: number, depth = 0) => (
    <NavLink key={JSON.stringify(to)} name={name} icon={icon} count={count} depth={depth}
      current={!!view && sameView(view, to)} go={() => choose(to)} />
  );
  const { backup, preferences } = status;
  return (
    <nav className="glass pane sidebar" aria-label="Vault">
      <Logo />
      <ul>
        {link({ kind: "all" }, "All items", Layers, counts?.all)}
        {link({ kind: "favourites" }, "Favourites", Star, counts?.favourites)}
        {(Object.keys(TYPES) as ItemType[]).map((type) =>
          link({ kind: "type", value: type }, TYPES[type].many, TYPES[type].icon, counts?.[type]))}
        {link({ kind: "trash" }, "Trash", Trash2, counts?.trash)}
      </ul>

      <div className="heading">
        <h2>Folders</h2>
        {view?.kind === "folder" && (
          <IconButton icon={Pencil} label="Edit folder"
            onClick={() => setFolder(browse?.folders.find((folder) => folder.id === view.value) ?? null)} />
        )}
        <IconButton icon={FolderPlus} label="New folder" onClick={() => setFolder("new")} />
      </div>
      <ul>
        {browse?.folders.map((folder) =>
          link({ kind: "folder", value: folder.id }, folder.name, Folder, folder.count, folder.depth))}
      </ul>

      {!!browse?.tags.length && (
        <>
          <div className="heading"><h2>Tags</h2></div>
          <ul>{browse.tags.map((tag) => link({ kind: "tag", value: tag.name }, tag.name, Tag, tag.count))}</ul>
        </>
      )}

      <button type="button" className="backup-box inner" onClick={openSettings}>
        <strong>
          {backup.problem ? <TriangleAlert size={20} aria-hidden /> : <HardDrive size={20} aria-hidden />}
          {backup.problem ? "Backup failed" : backup.last ? `Backed up ${ago(backup.last)}` : "No backup yet"}
        </strong>
        <span>
          {backup.problem
            ?? (!preferences.automatic_backups
              ? "Automatic backups are off."
              : backup.own_folder
              ? "Backups are on the same disk. Choose another drive in Settings."
              : "Backups go to the folder you chose.")}
        </span>
      </button>
      {folder && (
        <FolderDialog folder={folder === "new" ? null : folder} folders={browse?.folders ?? []}
          parent={view?.kind === "folder" ? view.value : null} onClose={() => setFolder(null)} done={changed}
          deleted={() => choose({ kind: "all" })} />
      )}
    </nav>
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

function FolderDialog(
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
