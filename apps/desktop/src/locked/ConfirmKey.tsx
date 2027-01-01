import { Printer, Save } from "lucide-react";
import { useEffect, useState } from "react";

import type { KeyCheck } from "../bindings/KeyCheck";
import type { KeyPurpose } from "../bindings/KeyPurpose";
import type { PendingKey } from "../bindings/PendingKey";
import { day } from "../format";
import { call } from "../ipc";
import { Button, Field, Form, Message, useAction, useToast } from "../ui";
import { Scene } from "./Scene";

const GROUPS = 14;

const TEXT: Record<KeyPurpose, { title: string; why: string; cancel: string }> = {
  create: {
    title: "Your recovery key",
    why: "If you forget the master password, this key is the only way back in.",
    cancel: "Cancel setup",
  },
  recover: {
    title: "Your new recovery key",
    why: "The key you just used stops working once you confirm this one.",
    cancel: "Cancel and keep the old password",
  },
  replace: {
    title: "Your new recovery key",
    why: "Your old password and recovery key stop working once you confirm this one.",
    cancel: "Cancel and keep the old password",
  },
};

export function ConfirmKey({ refresh }: { refresh: () => Promise<void> }) {
  const [pending, setPending] = useState<PendingKey | null>(null);
  const [typing, setTyping] = useState(false);
  const { run, busy, errorMessage } = useAction();
  const toast = useToast();
  useEffect(() => void run(async () => setPending(await call("pending_key"))), [run]);
  if (!pending) return <Scene title="Your recovery key">{errorMessage}</Scene>;

  const text = TEXT[pending.purpose];
  const cancel = () => run(async () => {
    await call("cancel_key");
    await refresh();
  });
  if (typing) return <TypeKey back={() => setTyping(false)} refresh={refresh} />;
  return (
    <>
      <Scene title={text.title}>
        <p>{text.why} Write it on paper, print it, or save it to a USB stick. Keep it away from this computer.</p>
        <KeyGroups value={pending.key} />
        <Message kind="info">
          Anyone with this key and your vault file can read everything. Don't photograph it or put it in cloud notes.
        </Message>
        {errorMessage}
        <div className="actions">
          <Button kind="primary" onClick={() => setTyping(true)}>I have it</Button>
          <Button icon={Printer} onClick={() => run(() => call("print_recovery_sheet"))}>Print</Button>
          <Button icon={Save} onClick={() => run(async () => {
            if (await call("save_recovery_sheet")) toast("Saved. The file is not encrypted, so move it off this computer.");
          })}>Save as a file</Button>
        </div>
        <div className="links"><Button kind="link" disabled={busy} onClick={cancel}>{text.cancel}</Button></div>
      </Scene>
      <Sheet pending={pending} />
    </>
  );
}

function KeyGroups({ value }: { value: string }) {
  return (
    <ol className="key-groups" aria-label="Recovery key, 14 groups">
      {value.split("-").map((group, i) => <li key={i}>{group}</li>)}
    </ol>
  );
}

/** Only this is printed. */
function Sheet({ pending }: { pending: PendingKey }) {
  return (
    <section className="sheet" aria-hidden>
      <h1>Yaksha recovery key</h1>
      <p>Vault: {pending.vault_name}<br />Made: {day(Date.now() / 1000)}</p>
      <KeyGroups value={pending.key} />
      <p>Anyone with this key and the vault file can open the vault. Keep this page somewhere safe.</p>
      <p>To use it, choose “Forgot your password?” on the lock screen. A newer recovery key for this vault replaces this one.</p>
    </section>
  );
}

function TypeKey({ back, refresh }: { back: () => void; refresh: () => Promise<void> }) {
  const [typed, setTyped] = useState("");
  const [check, setCheck] = useState<KeyCheck>({ groups: [], complete: false });
  const { run, busy, errorMessage } = useAction();
  useEffect(() => {
    let current = true;
    void call("check_key", { typed }).then((result) => current && setCheck(result), () => {});
    return () => {
      current = false;
    };
  }, [typed]);

  const right = check.groups.filter((group) => group === "right").length;
  const wrong = check.groups.flatMap((group, i) => (group === "wrong" ? [i + 1] : []));
  const progress = wrong.length
    ? `Check group ${wrong.slice(0, 3).join(", ")}${wrong.length > 3 ? " and later ones" : ""}.`
    : `${right} of ${GROUPS} groups right.`;
  return (
    <Scene title="Show that you have it">
      <p>Type the recovery key from your copy. You can leave out the dashes, and capitals don't matter.</p>
      <Form onSubmit={() => run(async () => {
        await call("confirm_key", { typed });
        await refresh();
      })}>
        <Field label="Recovery key" hint={<span role="status">{progress}</span>}>
          {(id, hintId) => (
            <textarea id={id} aria-describedby={hintId} className="input secret" rows={3} autoFocus spellCheck={false}
              autoComplete="off" value={typed} onChange={(event) => setTyped(event.target.value)}
              onKeyDown={(event) => {
                if (event.key === "Enter") {
                  event.preventDefault();
                  if (check.complete) event.currentTarget.form?.requestSubmit();
                }
              }} />
          )}
        </Field>
        <ol className="key-progress" aria-hidden>
          {Array.from({ length: GROUPS }, (_, i) => <li key={i} className={check.groups[i] ?? ""}>{i + 1}</li>)}
        </ol>
        {errorMessage}
        <div className="actions">
          <Button kind="primary" type="submit" busy={busy} disabled={!check.complete}>Finish</Button>
          <Button onClick={back}>Show the key again</Button>
        </div>
      </Form>
    </Scene>
  );
}
