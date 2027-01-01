import { useState } from "react";

import { call } from "../ipc";
import { Button, Field, Form, useAction } from "../ui";
import { NewPassword, problemWith } from "./NewPassword";
import { Scene } from "./Scene";

export function Recover(
  { name, startKey, refresh, back }: { name: string; startKey: string; refresh: () => Promise<void>; back: () => void },
) {
  const [recoveryKey, setRecoveryKey] = useState(startKey);
  const [value, setValue] = useState({ password: "", again: "" });
  const { run, busy, blocked, errorMessage } = useAction();
  return (
    <Scene title="Recover your vault">
      <p>Use the recovery key for “{name}” to choose a new master password. Your items stay as they are.</p>
      <Form onSubmit={() => run(async () => {
        await call("recover", { recoveryKey, newPassword: value.password });
        await refresh();
      })}>
        <Field label="Recovery key" hint="14 groups of 4 characters. Dashes and capitals don't matter.">
          {(id, hintId) => (
            <textarea id={id} aria-describedby={hintId} className="input secret" rows={3} autoFocus={!startKey}
              spellCheck={false} autoComplete="off" value={recoveryKey}
              onChange={(event) => setRecoveryKey(event.target.value)} />
          )}
        </Field>
        <NewPassword value={value} onChange={setValue} />
        {errorMessage}
        <div className="actions">
          <Button kind="primary" type="submit" busy={busy} disabled={blocked || !recoveryKey.trim() || !!problemWith(value)}>
            Next: new recovery key
          </Button>
          <Button kind="link" onClick={back}>Back</Button>
        </div>
      </Form>
    </Scene>
  );
}
