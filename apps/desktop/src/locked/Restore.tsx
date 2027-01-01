import { useEffect, useState } from "react";

import type { BackupSource } from "../bindings/BackupSource";
import type { BackupView } from "../bindings/BackupView";
import { moment } from "../format";
import { call } from "../ipc";
import { Button, Form, Message, useAction } from "../ui";
import { Scene } from "./Scene";
import { SecretEntry, type SecretValue } from "./SecretEntry";

export function Restore(
  { listed, refresh, back, onRestored }: {
    /** Whether a vault is selected whose backups can be listed. */
    listed?: boolean;
    refresh: () => Promise<void>;
    back: () => void;
    /** Gets the recovery key if that opened the backup, because a new password must follow. */
    onRestored?: (recoveryKey: string | null) => void;
  },
) {
  const [backups, setBackups] = useState<BackupView[]>([]);
  const [source, setSource] = useState<BackupSource | null>(null);
  const [picked, setPicked] = useState("");
  const [secret, setSecret] = useState<SecretValue>({ text: "", recoveryKey: false });
  const list = useAction();
  const { run, busy, blocked, errorMessage } = useAction();
  const load = list.run;
  useEffect(() => {
    if (!listed) return;
    void load(async () => {
      const found = await call("backups");
      setBackups(found);
      if (found[0]) setSource({ kind: "listed", value: found[0].file });
    });
  }, [listed, load]);

  return (
    <Scene title="Restore a backup">
      <p>Yaksha checks the backup and makes a new vault from it. Your current vault isn't changed.</p>
      <Form onSubmit={() => run(async () => {
        if (!source) return;
        await call("restore_backup", { source, secret: secret.text, recoveryKey: secret.recoveryKey });
        onRestored?.(secret.recoveryKey ? secret.text : null);
        await refresh();
      })}>
        {list.errorMessage}
        <fieldset className="choices">
          <legend>Backup</legend>
          {backups.map((backup) => (
            <label key={backup.file}>
              <input type="radio" name="backup" checked={source?.kind === "listed" && source.value === backup.file}
                onChange={() => setSource({ kind: "listed", value: backup.file })} />
              {moment(backup.made)}{backup.kind === "manual" && ", made by you"}
            </label>
          ))}
          {picked && (
            <label>
              <input type="radio" name="backup" checked={source?.kind === "picked"} onChange={() => setSource({ kind: "picked" })} />
              <span className="path">{picked}</span>
            </label>
          )}
          {!backups.length && !picked && <p className="quiet">No backup chosen yet.</p>}
        </fieldset>
        <Button onClick={() => run(async () => {
          if (!(await call("pick_backup"))) return;
          setPicked((await call("status")).backup.picked ?? "");
          setSource({ kind: "picked" });
        })}>Choose a backup file</Button>
        <SecretEntry value={secret} onChange={setSecret} />
        {errorMessage}
        {secret.recoveryKey && <Message kind="info">After this you choose a new master password.</Message>}
        <div className="actions">
          <Button kind="primary" type="submit" busy={busy} disabled={blocked || !source || !secret.text}>Restore</Button>
          <Button kind="link" onClick={back}>Back</Button>
        </div>
      </Form>
    </Scene>
  );
}
