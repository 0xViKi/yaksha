import { Check, FolderOpen, Monitor } from "lucide-react";
import { useCallback, useEffect, useState } from "react";

import type { Notice } from "../bindings/Notice";
import type { Place } from "../bindings/Place";
import type { SetupPlaces } from "../bindings/SetupPlaces";
import { call } from "../ipc";
import { Button, Form, Message, TextField, useAction } from "../ui";
import { NewPassword, problemWith } from "./NewPassword";
import { Restore } from "./Restore";
import { Scene } from "./Scene";
import { Steps } from "./Steps";

type Props = {
  first?: boolean;
  notice?: Notice | null;
  refresh: () => Promise<void>;
  back?: () => void;
  onRestored?: (recoveryKey: string | null) => void;
};

/** The first three steps of a new vault. Rust remembers the picked folders, and the recovery key comes next. */
export function Create({ first, notice, refresh, back, onRestored }: Props) {
  const [step, setStep] = useState<"password" | "vault" | "backups">("password");
  const [name, setName] = useState("My vault");
  const [value, setValue] = useState({ password: "", again: "" });
  const [restoring, setRestoring] = useState(false);
  const [places, setPlaces] = useState<SetupPlaces | null>(null);
  const { run, busy, blocked, errorMessage } = useAction();
  useEffect(() => void run(() => call("start_setup")), [run]);

  const look = useCallback(async () => setPlaces(await call("setup_places", { name })), [name]);
  const go = (next: typeof step) => run(async () => {
    await look();
    setStep(next);
  });
  if (restoring) return <Restore refresh={refresh} onRestored={onRestored} back={() => setRestoring(false)} />;

  if (step !== "password" && places) {
    const backups = step === "backups";
    const pick = () => run(async () => {
      if (await call("pick_setup_folder", { backups })) await look();
    });
    const reset = () => run(async () => {
      await call("reset_setup_folder", { backups });
      await look();
    });
    return (
      <Scene key={step} title={backups ? "Where should backups go?" : "Where should the vault live?"} steps={<Steps at={backups ? "Backups" : "Vault"} />}>
        <p>
          {backups
            ? "Yaksha copies the vault there by itself after you change something. The copies are encrypted like the vault."
            : "This is the file that you open every day. It is encrypted, and you can move it later."}
        </p>
        <PlaceChoice place={places[step]} pick={pick} reset={reset} busy={busy} />
        {backups && (places.same_disk
          ? <Message>The vault and its backups are on the same disk. If it breaks, you lose both. Choose a folder on another drive, such as a USB stick.</Message>
          : <Message kind="info">If one of the two disks breaks, the other still has your vault.</Message>)}
        {!backups && places.vault.synced && (
          <Message>
            {`This folder looks synced by ${places.vault.synced}. If you open the vault on two computers at once, one can overwrite the other.`}
          </Message>
        )}
        {errorMessage}
        <div className="actions">
          <Button kind="primary" busy={busy} onClick={() => (backups ? run(async () => {
            await call("create", { name, password: value.password });
            await refresh();
          }) : go("backups"))}>{backups ? "Next: recovery key" : "Next: backups"}</Button>
          <Button kind="link" disabled={busy} onClick={() => setStep(backups ? "vault" : "password")}>Back</Button>
        </div>
      </Scene>
    );
  }
  return (
    <Scene title={first ? "Welcome to Yaksha" : "Create a vault"} steps={<Steps at="Password" />}>
      {notice?.kind === "setup_cancelled" && (
        <Message>Setup stopped before the vault was saved. If you wrote down a recovery key, throw it away.</Message>
      )}
      <p>
        Your passwords go into an encrypted vault. The master password opens it.
        {" "}<strong>Nobody can reset it for you</strong>, so you also get a recovery key.
      </p>
      <Message kind="info">Yaksha has not been checked by independent experts yet. Use made-up passwords for now.</Message>
      <Form onSubmit={() => go("vault")}>
        <TextField label="Vault name" value={name} maxLength={60} onChange={(event) => setName(event.target.value)} />
        <NewPassword label="Master password" value={value} onChange={setValue} />
        {errorMessage}
        <div className="actions">
          <Button kind="primary" type="submit" busy={busy} disabled={blocked || !!problemWith(value) || !name.trim()}>Next: vault</Button>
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

function PlaceChoice({ place, pick, reset, busy }: { place: Place; pick: () => void; reset: () => void; busy: boolean }) {
  return (
    <div className="places-to-choose">
      <button type="button" className="place" aria-pressed={place.own} disabled={busy} onClick={reset}>
        <Monitor size={24} aria-hidden />
        <span><strong>This computer</strong><small>{place.own ? <span className="path">{place.path}</span> : "Yaksha's own folder"}</small></span>
        {place.own && <Check size={20} aria-hidden />}
      </button>
      <button type="button" className="place" aria-pressed={!place.own} disabled={busy} onClick={pick}>
        <FolderOpen size={24} aria-hidden />
        <span><strong>{place.own ? "Choose a folder" : "The folder you chose"}</strong>
          <small>{place.own ? "On this computer, a USB stick or another drive" : <span className="path">{place.path}</span>}</small></span>
        {!place.own && <Check size={20} aria-hidden />}
      </button>
    </div>
  );
}
