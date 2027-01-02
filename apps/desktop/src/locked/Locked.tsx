import { Lock, LockOpen } from "lucide-react";
import { useState } from "react";

import type { LockReason } from "../bindings/LockReason";
import type { Notice } from "../bindings/Notice";
import type { Status } from "../bindings/Status";
import { call } from "../ipc";
import { Button, Confirm, Form, Message, PasswordField, Select, useAction } from "../ui";
import { Create } from "./Create";
import { Recover } from "./Recover";
import { Restore } from "./Restore";
import { Scene } from "./Scene";

const REASONS: Record<LockReason, string | null> = {
  user: null,
  closing: null,
  idle: "Locked because nobody used it for a while.",
  sleep: "Locked because the computer went to sleep.",
  screen_locked: "Locked with the computer's screen.",
  screen_off: "Locked because the screen went to sleep.",
  minimised: "Locked because the window was minimised.",
};

/** Milliseconds that the guardian needs to open up. */
const UNLOCK_TIME = 450;
const lessMotion = () =>
  document.documentElement.classList.contains("still") || matchMedia("(prefers-reduced-motion: reduce)").matches;

/** Set to `restore` or `restore:5` before locking, to go straight to restoring. The page starts again in between. */
export const AFTER_LOCK = "after-lock";

export function Locked(
  { status, startKey = "", only, refresh }: {
    status: Status;
    startKey?: string;
    /** Nothing but unlocking, in the generator's window. */
    only?: boolean;
    refresh: () => Promise<void>;
  },
) {
  const [after] = useState(() => sessionStorage.getItem(AFTER_LOCK));
  const [place, setPlace] = useState<"unlock" | "recover" | "restore" | "create">(() => {
    sessionStorage.removeItem(AFTER_LOCK);
    return startKey ? "recover" : after ? "restore" : "unlock";
  });
  const [recoveryKey, setRecoveryKey] = useState(startKey);
  const [password, setPassword] = useState("");
  const [opening, setOpening] = useState(false);
  const [forgetting, setForgetting] = useState(false);
  const { run, busy, blocked, error, errorMessage } = useAction();
  const back = () => setPlace("unlock");
  const vault = status.vaults[status.current];

  if (place === "create") return <Create refresh={refresh} back={back} />;
  if (place === "recover") return <Recover name={vault?.name ?? ""} startKey={recoveryKey} refresh={refresh} back={back} />;
  if (place === "restore") {
    return (
      <Restore listed sequence={Number(after?.split(":")[1]) || undefined} refresh={refresh} back={back} onRestored={(key) => {
        setRecoveryKey(key ?? "");
        setPlace(key ? "recover" : "unlock");
      }} />
    );
  }
  return (
    <Scene title="Vault locked" icon={<Lock size={20} aria-hidden />} guardian opening={opening} failed={error?.code === "wrong_password"}>
      {only ? <p>Unlock it to make a new password for your browser.</p> : <NoticeText notice={status.notice} />}
      <Form onSubmit={() => run(async () => {
        try {
          await call("unlock", { password });
        } finally {
          setPassword("");
        }
        setOpening(true);
        await new Promise((done) => setTimeout(done, lessMotion() ? 0 : UNLOCK_TIME));
        // The open vault gets a new page, whose memory never held the password.
        await call("start_page_again");
      })}>
        {status.vaults.length > 1 && (
          <Select label="Vault" value={status.current} options={status.vaults.map((vault, i) => [i, vault.name])}
            onChange={(index) => run(async () => {
              await call("select_vault", { index });
              await refresh();
            })} />
        )}
        <PasswordField label="Master password" value={password} autoFocus disabled={busy}
          onChange={(event) => setPassword(event.target.value)} />
        {errorMessage}
        <div className="actions">
          <Button kind="primary" type="submit" icon={LockOpen} busy={busy} disabled={blocked || !password}>Unlock</Button>
          {!only && <Button kind="link" onClick={() => setPlace("recover")}>Forgot your password?</Button>}
        </div>
      </Form>
      <p className="quiet">
        {vault && status.vaults.length === 1 && <>“{vault.name}” is</>}
        {vault && status.vaults.length > 1 && "Your vaults are"} stored on this computer and open offline.
      </p>
      {!only && <details className="more" open={error?.code === "missing_file" || error?.code === "damaged"}>
        <summary>More choices</summary>
        <div className="links">
          <Button kind="link" onClick={() => setPlace("restore")}>Restore a backup</Button>
          <Button kind="link" onClick={() => run(async () => {
            if (await call("pick_vault")) await refresh();
          })}>Open another vault file</Button>
          <Button kind="link" onClick={() => setPlace("create")}>Create a new vault</Button>
          <Button kind="link" onClick={() => setForgetting(true)}>Remove from this list</Button>
        </div>
      </details>}
      {forgetting && vault && (
        <Confirm title="Remove from the list?" yes="Remove"
          text={<>“{vault.name}” leaves this list, but its file stays at <span className="path">{vault.location}</span></>}
          action={async () => {
            await call("forget_vault");
            await refresh();
          }} onClose={() => setForgetting(false)} />
      )}
    </Scene>
  );
}

function NoticeText({ notice }: { notice: Notice | null }) {
  switch (notice?.kind) {
    case "locked": {
      const reason = REASONS[notice.value];
      return reason && <p>{reason}</p>;
    }
    case "setup_cancelled":
      return <Message>Setup stopped before the new vault was saved. If you wrote down a recovery key, throw it away.</Message>;
    case "key_change_cancelled":
      return (
        <Message>
          The change stopped before you confirmed the new recovery key. Your old password and old key still work. Throw the new key away.
        </Message>
      );
    case "restored":
      return <Message kind="info">The backup is restored as a new vault. Open it with the password it had then.</Message>;
    default:
      return null;
  }
}
