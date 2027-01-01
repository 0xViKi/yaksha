import { useEffect, useState } from "react";

import type { BackupSource } from "../bindings/BackupSource";
import type { SnapshotView } from "../bindings/SnapshotView";
import { count, moment } from "../format";
import { call } from "../ipc";
import { Button, Form, Message, useAction } from "../ui";
import { Scene } from "./Scene";
import { SecretEntry, type SecretValue } from "./SecretEntry";

type Choice = { source: BackupSource; name: string; detail?: string };

const same = (a: BackupSource | null, b: BackupSource) => JSON.stringify(a) === JSON.stringify(b);

/** Notes are encrypted, so only the time and the number of items can help to choose. */
const choices = (snapshots: SnapshotView[], kind: "snapshot" | "picked_snapshot"): Choice[] =>
  snapshots.map(({ sequence, made, manual, items }) => ({
    source: { kind, value: sequence },
    name: moment(made),
    detail: `${count(items, "item")}${manual ? ", taken by you" : ""}`,
  }));

export function Restore(
  { listed, sequence, refresh, back, onRestored }: {
    /** Whether a vault is selected whose backups can be listed. */
    listed?: boolean;
    /** The snapshot that the user chose before the vault locked. */
    sequence?: number;
    refresh: () => Promise<void>;
    back: () => void;
    /** Gets the recovery key if that opened the backup, because a new password must follow. */
    onRestored?: (recoveryKey: string | null) => void;
  },
) {
  const [snapshots, setSnapshots] = useState<Choice[]>([]);
  const [copies, setCopies] = useState<Choice[]>([]);
  const [picked, setPicked] = useState<{ name: string; choices: Choice[] } | null>(null);
  const [source, setSource] = useState<BackupSource | null>(null);
  const [secret, setSecret] = useState<SecretValue>({ text: "", recoveryKey: false });
  const list = useAction();
  const { run, busy, blocked, errorMessage } = useAction();
  const load = list.run;
  useEffect(() => {
    if (!listed) return;
    void load(async () => {
      const copies = (await call("backups")).map((copy): Choice => ({ source: { kind: "listed", value: copy.file }, name: moment(copy.made), detail: "full copy" }));
      setCopies(copies);
      setSource(copies[0]?.source ?? null);
      // A damaged history is an error here, but the copies above still work.
      const snapshots = choices(await call("snapshots"), "snapshot");
      setSnapshots(snapshots);
      const wanted = snapshots.find((choice) => choice.source.kind === "snapshot" && choice.source.value === sequence) ?? snapshots[0];
      if (wanted) setSource(wanted.source);
    });
  }, [listed, sequence, load]);

  const shown = picked ? picked.choices : [...snapshots, ...copies];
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
          <legend>{picked ? <>In <span className="path">{picked.name}</span></> : "On this computer"}</legend>
          <div className="choice-list">
            {shown.map((choice) => (
              <label key={JSON.stringify(choice.source)}>
                <input type="radio" name="backup" checked={same(source, choice.source)} onChange={() => setSource(choice.source)} />
                <span>{choice.name}{choice.detail && <span className="muted">{` ${choice.detail}`}</span>}</span>
              </label>
            ))}
          </div>
          {!shown.length && (
            <p className="quiet">None. Look for a file that ends in “.yaksha” or “.yaksha-history”, for example on your USB stick.</p>
          )}
        </fieldset>
        <Button onClick={() => run(async () => {
          if (!(await call("pick_backup"))) return;
          const file = (await call("status")).backup.picked;
          if (!file) return;
          const found: Choice[] = file.history
            ? choices(await call("picked_snapshots"), "picked_snapshot")
            : [{ source: { kind: "picked" }, name: "The vault in this file" }];
          setPicked({ name: file.name, choices: found });
          setSource(found[0]?.source ?? null);
        })}>Choose a backup file</Button>
        {picked && snapshots.length + copies.length > 0 && (
          <Button kind="link" onClick={() => {
            setPicked(null);
            setSource((snapshots[0] ?? copies[0])?.source ?? null);
          }}>Use one from this computer</Button>
        )}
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
