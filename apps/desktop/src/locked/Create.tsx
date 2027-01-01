import { useState } from "react";

import type { Notice } from "../bindings/Notice";
import { call } from "../ipc";
import { Button, Form, Message, TextField, useAction } from "../ui";
import { NewPassword, problemWith } from "./NewPassword";
import { Restore } from "./Restore";
import { Scene } from "./Scene";

export function Create(
  { first, notice, refresh, back, onRestored }: {
    first?: boolean;
    notice?: Notice | null;
    refresh: () => Promise<void>;
    back?: () => void;
    onRestored?: (recoveryKey: string | null) => void;
  },
) {
  const [name, setName] = useState("My vault");
  const [value, setValue] = useState({ password: "", again: "" });
  const [restoring, setRestoring] = useState(false);
  const { run, busy, blocked, errorMessage } = useAction();
  if (restoring) return <Restore refresh={refresh} onRestored={onRestored} back={() => setRestoring(false)} />;

  return (
    <Scene title={first ? "Welcome to Yaksha" : "Create a vault"}>
      {notice?.kind === "setup_cancelled" && (
        <Message>Setup stopped before the vault was saved. If you wrote down a recovery key, throw it away.</Message>
      )}
      <p>
        Your passwords go into an encrypted vault on this computer. The master password opens it.
        {" "}<strong>Nobody can reset it for you</strong>, so the next step gives you a recovery key.
      </p>
      <Message kind="info">Yaksha has not been checked by independent experts yet. Use made-up passwords for now.</Message>
      <Form onSubmit={() => run(async () => {
        await call("create", { name, password: value.password });
        await refresh();
      })}>
        <TextField label="Vault name" value={name} maxLength={60} onChange={(event) => setName(event.target.value)} />
        <NewPassword label="Master password" value={value} onChange={setValue} />
        {errorMessage}
        <div className="actions">
          <Button kind="primary" type="submit" busy={busy} disabled={blocked || !!problemWith(value) || !name.trim()}>
            {busy ? "Preparing" : "Next: recovery key"}
          </Button>
          {back && <Button kind="link" onClick={back}>Back</Button>}
        </div>
      </Form>
      {first && (
        <div className="links">
          <Button kind="link" onClick={() => run(async () => {
            if (await call("pick_vault")) await refresh();
          })}>Open a vault file</Button>
          <Button kind="link" onClick={() => setRestoring(true)}>Restore a backup</Button>
        </div>
      )}
    </Scene>
  );
}
