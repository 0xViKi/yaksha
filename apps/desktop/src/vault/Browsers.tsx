// Which browsers may ask Yaksha for logins.
import { listen } from "@tauri-apps/api/event";
import { AppWindow } from "lucide-react";
import { useCallback, useEffect, useState } from "react";

import type { AllowedView } from "../bindings/AllowedView";
import type { BrowsersView } from "../bindings/BrowsersView";
import type { PairingView } from "../bindings/PairingView";
import type { WishView } from "../bindings/WishView";
import { ago, day, halves } from "../format";
import { call } from "../ipc";
import { Button, Check, Confirm, Dialog, Message, TextField, useAction } from "../ui";
import { Generator } from "./Generator";

/** Loads now, and again whenever a browser did something. */
function useNews(load: () => Promise<void>) {
  useEffect(() => {
    const look = () => void load().catch(() => {});
    const stop = listen("browsers", look);
    void stop.then(look);
    return () => void stop.then((stop) => stop());
  }, [load]);
}

export function Browsers() {
  const [view, setView] = useState<BrowsersView | null>(null);
  const [removing, setRemoving] = useState<AllowedView | null>(null);
  const { run, errorMessage } = useAction();
  const load = useCallback(async () => setView(await call("browsers")), []);
  useNews(load);
  if (!view) return errorMessage;

  const here = view.browsers.filter((browser) => browser.usable || browser.on);
  const sandboxed = view.browsers.filter((browser) => browser.sandboxed).map((browser) => browser.name);
  return (
    <>
      <Message kind="info">Turn on your browser here, then load Yaksha's extension in it and press Connect there. The extension is a test version, and isn't in any store yet.</Message>
      {errorMessage}
      <div>
        <h2>On this computer</h2>
        {here.map((browser) => (
          <Check key={browser.id} label={browser.name} checked={browser.on} hint={browser.usable ? undefined : "It is no longer installed for you."}
            onChange={(on) => void run(async () => {
              try {
                await call("set_browser", { id: browser.id, on });
              } finally {
                await load();
              }
            })} />
        ))}
        {!here.length && <p className="muted">Yaksha found no browser that it can work with. Start the browser once, then come back.</p>}
        {sandboxed.length > 0 && (
          <p className="quiet">{sandboxed.join(" and ")} {sandboxed.length > 1 ? "are" : "is"} also here as a Flatpak or Snap. Those are shut off from other programs, so Yaksha can't work with them yet.</p>
        )}
      </div>
      <div>
        <h2>Allowed</h2>
        {view.allowed.length > 0 && (
          <ul className="place-list">
            {view.allowed.map((browser) => (
              <li key={browser.id} className="inner">
                <AppWindow size={22} aria-hidden />
                <div>
                  <strong>{browser.name}</strong>
                  <p className="muted">{browser.connected ? "Connected now" : "Not connected"}, allowed on {day(browser.added)}</p>
                  <div className="links">
                    <Button kind="link" aria-label={`Remove ${browser.name}`} onClick={() => setRemoving(browser)}>Remove</Button>
                  </div>
                </div>
              </li>
            ))}
          </ul>
        )}
        <p className="quiet">
          An allowed browser sees which logins fit the open page, and gets one of them at a time. It can't read the rest of the vault, and gets
          nothing while the vault is locked.
        </p>
      </div>
      <div>
        <h2>Given to browsers</h2>
        {view.filled.length > 0 ? (
          <ul className="given">
            {view.filled.map((filled, index) => (
              <li key={index}>
                <span><strong>{filled.title}</strong>{filled.code && " (code)"}</span>
                <span className="muted">{`${filled.site}, ${filled.browser}, ${ago(filled.at)}`}</span>
              </li>
            ))}
          </ul>
        ) : <p className="muted">Nothing since you unlocked the vault.</p>}
        <p className="quiet">This list is only in memory, and ends when the vault locks.</p>
      </div>
      {removing && (
        <Confirm title={`Remove ${removing.name}?`} text="It loses access at once. To use it again, you allow it again." yes="Remove" danger
          action={async () => {
            await call("remove_browser", { id: removing.id });
            await load();
          }} onClose={() => setRemoving(null)} />
      )}
    </>
  );
}

/** A browser asks. Both show the same digits, so that the user knows which one it is. */
export function Pairing() {
  const [pairing, setPairing] = useState<PairingView | null>(null);
  // Only this part of the status, so that nothing else on the screen changes.
  const load = useCallback(async () => setPairing((await call("status")).pairing), []);
  useNews(load);
  return pairing && <PairingDialog key={pairing.code} pairing={pairing} done={load} />;
}

function PairingDialog({ pairing, done }: { pairing: PairingView; done: () => Promise<void> }) {
  const { run, busy, errorMessage } = useAction();
  const refuse = () => void run(async () => {
    await call("refuse_browser");
    await done();
  });
  return (
    <Dialog title="Allow a browser?" onClose={refuse}>
      <p>A browser wants to use your logins. It calls itself <strong>{pairing.name}</strong> and must show the same number:</p>
      <p className="pairing-code" aria-label={[...pairing.code].join(" ")} role="img">{halves(pairing.code)}</p>
      <p className="muted">If you didn't just connect a browser, or its number is different, don't allow it.</p>
      {errorMessage}
      <footer>
        <Button disabled={busy} onClick={refuse}>Don't allow</Button>
        <Button kind="primary" busy={busy} onClick={() => run(async () => {
          try {
            await call("allow_browser", { code: pairing.code });
          } finally {
            await done();
          }
        })}>It's the same, allow</Button>
      </footer>
    </Dialog>
  );
}

/** What a browser asked for, and only the user can do. */
export function Wishes() {
  const [wish, setWish] = useState<WishView | null>(null);
  const load = useCallback(async () => setWish((await call("status")).wish), []);
  useNews(load);
  if (!wish) return null;
  const Shown = wish.kind === "new_login" ? NewLogin : UseHere;
  return <Shown key={wish.number} wish={wish} done={load} />;
}

function NewLogin({ wish, done }: { wish: WishView; done: () => Promise<void> }) {
  const [username, setUsername] = useState(wish.username);
  const { run, busy, errorMessage } = useAction();
  const close = () => void run(async () => {
    await call("dismiss_wish", { number: wish.number });
    await done();
  });
  if (!wish.site) return <Dialog title="Generator" onClose={close}><Generator /></Dialog>;
  const save = (password: string) => void run(async () => {
    await call("make_login", { number: wish.number, username, password });
    await done();
  });
  return (
    <Dialog title={`New login for ${wish.site}`} onClose={close}>
      <TextField label="Username" value={username} onChange={(event) => setUsername(event.target.value)} />
      {errorMessage}
      <Generator use={save} name="Save and fill" busy={busy} />
    </Dialog>
  );
}

function UseHere({ wish, done }: { wish: WishView; done: () => Promise<void> }) {
  const { run, busy, errorMessage } = useAction();
  const close = () => void run(async () => {
    await call("dismiss_wish", { number: wish.number });
    await done();
  });
  return (
    <Dialog title="Use this login here too?" onClose={close}>
      <p><strong>{wish.title}</strong>{wish.username && `, ${wish.username},`} is saved for <strong>{wish.saved}</strong>. Your browser is at:</p>
      <p className="address">{wish.site}</p>
      <p className="muted">Both belong to the same website. If you agree, Yaksha adds this address to the login.</p>
      {errorMessage}
      <footer>
        <Button disabled={busy} onClick={close}>Not here</Button>
        <Button kind="primary" busy={busy} onClick={() => run(async () => {
          try {
            await call("use_here", { number: wish.number });
          } finally {
            await done();
          }
        })}>Use here too</Button>
      </footer>
    </Dialog>
  );
}
