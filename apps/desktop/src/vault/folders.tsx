import { useState } from "react";

import type { FolderView } from "../bindings/FolderView";
import { call } from "../ipc";
import { Button, Dialog, Form, Message, Select, TextField, useAction } from "../ui";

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
