import { Printer, Save } from "lucide-react";
import { type ReactNode, useEffect, useState } from "react";

import type { KeyCheck } from "../bindings/KeyCheck";
import type { KeyPurpose } from "../bindings/KeyPurpose";
import type { PendingKey } from "../bindings/PendingKey";
import type { SheetRisk } from "../bindings/SheetRisk";
import type { Status } from "../bindings/Status";
import { day } from "../format";
import { call } from "../ipc";
import { Mark } from "../Mark";
import { Button, Confirm, Field, Form, Message, useAction, useToast } from "../ui";
import { Scene } from "./Scene";
import { Steps } from "./Steps";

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

const RISKS: Record<SheetRisk, string> = {
  beside_vault: "That folder holds your vault. Whoever gets the folder could open the vault without your password.",
  in_backups: "That folder holds your backups. Whoever gets the folder could open them without your password.",
  synced: "That folder looks synced to the internet. Whoever gets into that account would have your recovery key.",
};

export function ConfirmKey({ refresh }: { refresh: () => Promise<void> }) {
  const [pending, setPending] = useState<PendingKey | null>(null);
  const [typing, setTyping] = useState(false);
  const [risk, setRisk] = useState<SheetRisk | null>(null);
  const [ready, setReady] = useState<Status | null>(null);
  const { run, busy, errorMessage } = useAction();
  const toast = useToast();
  useEffect(() => void run(async () => setPending(await call("pending_key"))), [run]);
  // A new page, whose memory never held the password or the key.
  const open = () => call("start_page_again");
  if (ready) return <Ready status={ready} done={open} />;
  if (!pending) return <Scene title="Your recovery key">{errorMessage}</Scene>;

  const text = TEXT[pending.purpose];
  const cancel = () => run(async () => {
    await call("cancel_key");
    await refresh();
  });
  const save = async (anyway: boolean) => {
    const [saved, risk] = await call("save_recovery_sheet", { anyway });
    setRisk(risk);
    if (saved) toast("Saved. The file is not encrypted, so keep it away from this computer.");
  };
  const steps = pending.purpose === "create" && <Steps at="Recovery" />;
  if (typing) {
    return (
      <TypeKey steps={steps} back={() => setTyping(false)} done={async () => {
        if (pending.purpose === "create") setReady(await call("status"));
        else await open();
      }} />
    );
  }
  return (
    <>
      <Scene title={text.title} steps={steps}>
        <p>{text.why} Write it on paper, print it, or save it to a USB stick. Keep it away from this computer.</p>
        <KeyGroups value={pending.key} />
        <Message kind="info">
          Anyone with this key and your vault file can read everything. Don't photograph it or put it in cloud notes.
        </Message>
        {errorMessage}
        <div className="actions">
          <Button kind="primary" onClick={() => setTyping(true)}>I have it</Button>
          <Button icon={Printer} onClick={() => run(() => call("print_recovery_sheet"))}>Print</Button>
          <Button icon={Save} onClick={() => run(() => save(false))}>Save as a file</Button>
        </div>
        <div className="links"><Button kind="link" disabled={busy} onClick={cancel}>{text.cancel}</Button></div>
      </Scene>
      <Sheet pending={pending} />
      {risk && (
        <Confirm title="Save the key there?" text={`${RISKS[risk]} A USB stick kept elsewhere is safer.`} yes="Save it there anyway" danger
          action={() => save(true)} onClose={() => setRisk(null)} />
      )}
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

function TypeKey({ steps, back, done }: { steps: ReactNode; back: () => void; done: () => Promise<unknown> }) {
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
    <Scene title="Show that you have it" steps={steps}>
      <p>Type the recovery key from your copy. You can leave out the dashes, and capitals don't matter.</p>
      <Form onSubmit={() => run(async () => {
        await call("confirm_key", { typed });
        await done();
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

/** The vault is open already. This only says where everything is. */
function Ready({ status, done }: { status: Status; done: () => Promise<unknown> }) {
  const vault = status.vaults[status.current];
  const { backup } = status;
  return (
    <Scene title={`“${vault?.name}” is ready`} steps={<Steps at="Ready" />}>
      <div className="ready-mark"><Mark size={110} open /></div>
      <dl className="where">
        <div className="inner"><dt>Vault</dt><dd className="path">{vault?.location}</dd></div>
        <div className="inner"><dt>Backups</dt>{backup.places.map(({ folder }) => <dd key={folder} className="path">{folder}</dd>)}</div>
      </dl>
      {backup.same_disk && <Message>All of these are on one disk. Add a folder on another drive later, under Backups.</Message>}
      <p>Keep the recovery key away from all of them. You can move the vault in Settings, and add more places under Backups.</p>
      <div className="actions"><Button kind="primary" autoFocus onClick={() => void done()}>Open the vault</Button></div>
    </Scene>
  );
}
