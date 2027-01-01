import { useEffect, useState } from "react";

import type { ItemView } from "../bindings/ItemView";
import type { VersionView } from "../bindings/VersionView";
import { moment } from "../format";
import { call } from "../ipc";
import { Button, Dialog, Message, useAction, useToast } from "../ui";
import { ItemFields } from "./Detail";

export function History(
  { id, title, canRestore, hideAfter, onClose, changed }: {
    id: string;
    title: string;
    canRestore: boolean;
    hideAfter: number;
    onClose: () => void;
    changed: () => void;
  },
) {
  const [versions, setVersions] = useState<VersionView[]>([]);
  const [revision, setRevision] = useState<number | null>(null);
  const [item, setItem] = useState<ItemView | null>(null);
  const { run, busy, errorMessage } = useAction();
  const toast = useToast();
  useEffect(() => void run(async () => {
    const versions = await call("history", { id });
    setVersions(versions);
    setRevision((versions[1] ?? versions[0])?.revision ?? null);
  }), [id, run]);
  useEffect(() => {
    if (revision === null) return;
    void run(async () => setItem(await call("item", { id, revision })));
  }, [id, revision, run]);

  return (
    <Dialog title={`Older versions of “${title}”`} wide onClose={onClose}>
      <div className="history">
        <ul aria-label="Versions">
          {versions.map((version, i) => (
            <li key={version.revision}>
              <button type="button" className="version" aria-pressed={version.revision === revision} onClick={() => setRevision(version.revision)}>
                <strong>{version.current ? "Now" : moment(version.modified)}</strong>
                <span>{changesIn(version, i === versions.length - 1)}</span>
              </button>
            </li>
          ))}
        </ul>
        <div>
          {errorMessage}
          {item && (
            <>
              {item.title !== title && <p>Name: {item.title}</p>}
              <ItemFields key={item.revision} item={item} hideAfter={hideAfter} />
              {!item.current && canRestore && (
                <>
                  <Message kind="info">Bringing this version back adds it as the newest one. Nothing is lost.</Message>
                  <Button kind="primary" busy={busy} onClick={() => run(async () => {
                    await call("restore_version", { id, revision: item.revision });
                    toast("The older version is back.");
                    changed();
                    onClose();
                  })}>Use this version</Button>
                </>
              )}
            </>
          )}
        </div>
      </div>
    </Dialog>
  );
}

function changesIn({ revision, changed }: VersionView, oldest: boolean): string {
  if (oldest) return revision === 1 ? "Created" : "Oldest version kept";
  if (!changed.length) return "Saved again";
  const list = new Intl.ListFormat("en", { type: "conjunction" }).format(changed);
  return changed[0]?.startsWith("moved") || changed[0]?.startsWith("taken")
    ? list[0]?.toUpperCase() + list.slice(1)
    : `Changed: ${list}`;
}
