import { ALargeSmall, Copy, ExternalLink, Eye, EyeOff, Folder, Pencil, RotateCcw, Star, Tag, Trash2 } from "lucide-react";
import { type ReactNode, useCallback, useEffect, useState } from "react";

import type { CodeView } from "../bindings/CodeView";
import type { FolderView } from "../bindings/FolderView";
import type { ItemView } from "../bindings/ItemView";
import { count, day, halves } from "../format";
import { asError, call } from "../ipc";
import { Resolved } from "../motion";
import { Button, Check, Dialog, Form, IconButton, Message, PasswordField, StrengthMeter, useAction, useCopy, useToast } from "../ui";
import { ItemIcon } from "./actions";
import { History } from "./History";
import { LargeType } from "./LargeType";
import { folderOptions } from "./folders";
import { fieldLabel } from "./types";

export function Detail(
  { id, changes, folders, hideAfter, changed, edit, close }: {
    id: string;
    changes: number;
    folders: FolderView[];
    hideAfter: number;
    changed: () => void;
    edit: () => void;
    /** Closes this item, unless another one is open by now. */
    close: (id: string) => void;
  },
) {
  const [item, setItem] = useState<ItemView | null>(null);
  const [history, setHistory] = useState(false);
  const [deleting, setDeleting] = useState(false);
  const { run, busy, errorMessage } = useAction();
  const toast = useToast();
  useEffect(() => void run(async () => setItem(await call("item", { id, revision: null }))), [id, changes, run]);
  if (!item) return errorMessage;

  const act = (action: () => Promise<unknown>, done: string) => run(async () => {
    await action();
    toast(done);
    changed();
    close(id);
  });
  const place = folderOptions(folders, "").find(([folder]) => folder === item.folder)?.[1];
  return (
    <>
      <div className="detail-head">
        <ItemIcon row={item} />
        <h1>{item.title}</h1>
        <div className="head-actions">
        {item.trashed === null ? (
          <>
            <IconButton icon={Star} filled={item.favourite} aria-pressed={item.favourite} label="Favourite"
              onClick={() => run(async () => {
                await call("set_favourite", { id, favourite: !item.favourite });
                changed();
              })} />
            <IconButton icon={Trash2} label="Move to Trash" disabled={busy}
              onClick={() => act(() => call("trash", { id }), `“${item.title}” is in Trash.`)} />
            <Button kind="primary" icon={Pencil} onClick={edit}>Edit</Button>
          </>
        ) : (
          <>
            <Button kind="danger" onClick={() => setDeleting(true)}>Delete forever</Button>
            <Button kind="primary" icon={RotateCcw} busy={busy}
              onClick={() => act(() => call("untrash", { id }), `“${item.title}” is back in your vault.`)}>Put back</Button>
          </>
        )}
        </div>
      </div>
      {errorMessage}
      {item.trashed !== null && <Message kind="info">In Trash since {day(item.trashed)}.</Message>}
      <ItemFields item={item} hideAfter={hideAfter} openWebsite={(index) =>
        void call("open_website", { id, index }).catch((error) => toast(asError(error).message))} />
      <div className="facts">
        {item.strength && <div className="inner"><span>Password strength</span><StrengthMeter strength={item.strength} /></div>}
        <div className="inner">
          <span>Last changed</span>
          <strong>{day(item.modified)}</strong>
          {item.versions > 1 && (
            <Button kind="link" onClick={() => setHistory(true)}>See {count(item.versions - 1, "older version")}</Button>
          )}
        </div>
      </div>
      {(place || item.tags.length > 0) && (
        <p className="places-of">
          {place && <span><Folder size={16} aria-hidden /><span className="only-heard">Folder: </span>{place}</span>}
          {item.tags.map((tag) => <span key={tag}><Tag size={16} aria-hidden /><span className="only-heard">Tag: </span>{tag}</span>)}
        </p>
      )}
      {history && (
        <History id={id} title={item.title} canRestore={item.trashed === null} hideAfter={hideAfter}
          onClose={() => setHistory(false)} changed={changed} />
      )}
      {deleting && <DeleteForever item={item} onClose={() => setDeleting(false)} done={() => {
        changed();
        close(id);
      }} />}
    </>
  );
}

/** Username, fields and notes of one version. */
export function ItemFields(
  { item, hideAfter, openWebsite }: { item: ItemView; hideAfter: number; openWebsite?: (index: number) => void },
) {
  const copy = useCopy();
  const plain = (label: string, text: string) => (
    <FieldRow key={label} label={label} value={text}>
      <IconButton icon={Copy} label={`Copy ${label.toLowerCase()}`} onClick={() => copy(label, () => call("copy_text", { text }))} />
    </FieldRow>
  );
  return (
    <div className="fields">
      {item.username && plain("Username", item.username)}
      {item.fields.map((field, index) => {
        const label = fieldLabel(field.name);
        return field.one_time ? <CodeRow key={index} item={item} label={label} /> : field.value === null
          ? <ConcealedRow key={index} item={item} index={index} label={label} hideAfter={hideAfter} />
          : plain(label, field.value);
      })}
      {item.urls.map((url, index) => (
        <FieldRow key={url} label={item.urls.length > 1 ? `Website ${index + 1}` : "Website"} value={url}>
          {openWebsite && <IconButton icon={ExternalLink} label={`Open ${url} in your browser`} onClick={() => openWebsite(index)} />}
          <IconButton icon={Copy} label={`Copy website${item.urls.length > 1 ? ` ${index + 1}` : ""}`}
            onClick={() => copy("Website", () => call("copy_text", { text: url }))} />
        </FieldRow>
      ))}
      {item.notes && (
        <section className="notes">
          <h2>Notes</h2>
          <p>{item.notes}</p>
        </section>
      )}
    </div>
  );
}

function FieldRow({ label, value, children }: { label: string; value: ReactNode; children: ReactNode }) {
  return (
    <div className="inner field-row">
      <div><span>{label}</span><div className="value">{value}</div></div>
      {children}
    </div>
  );
}

function ConcealedRow({ item, index, label, hideAfter }: { item: ItemView; index: number; label: string; hideAfter: number }) {
  const [shown, setShown] = useState<string | null>(null);
  const [large, setLarge] = useState<string | null>(null);
  const closeLarge = useCallback(() => setLarge(null), []);
  const copy = useCopy();
  const toast = useToast();
  const where = { id: item.id, revision: item.revision, field: index };
  useEffect(() => {
    if (shown === null) return;
    const timer = setTimeout(() => setShown(null), hideAfter * 1000);
    return () => clearTimeout(timer);
  }, [shown, hideAfter]);
  const reveal = (show: (text: string) => void) =>
    call("reveal", where).then(show, (error) => toast(asError(error).message));
  return (
    <FieldRow label={label} value={shown === null
      ? <span className="dots" role="img" aria-label="Hidden">••••••••••••</span>
      : <Resolved text={shown} />}>
      <IconButton icon={ALargeSmall} label={`Show ${label.toLowerCase()} in large type`} onClick={() => void reveal(setLarge)} />
      <IconButton icon={shown === null ? Eye : EyeOff} label={`${shown === null ? "Show" : "Hide"} ${label.toLowerCase()}`}
        onClick={() => void (shown === null ? reveal(setShown) : setShown(null))} />
      <IconButton icon={Copy} label={`Copy ${label.toLowerCase()}`} onClick={() => copy(label, () => call("copy_field", where))} />
      {large !== null && <LargeType title={`${label} of ${item.title}`} text={large} hideAfter={hideAfter} onClose={closeLarge} />}
    </FieldRow>
  );
}

/** The code of this moment, with the time it has left. */
function CodeRow({ item, label }: { item: ItemView; label: string }) {
  const [view, setView] = useState<CodeView | null>(null);
  const [now, setNow] = useState(() => Date.now() / 1000);
  const copy = useCopy();
  const toast = useToast();
  const { id, revision } = item;
  const over = !view || now >= view.ends;
  useEffect(() => {
    if (!over) return;
    let current = true;
    call("one_time_code", { id, revision }).then(
      (next) => current && setView(next),
      (error) => current && toast(asError(error).message),
    );
    return () => {
      current = false;
    };
    // `view` too: a code can end on its way here, and then the next one is needed at once.
  }, [over, view, id, revision, toast]);
  useEffect(() => {
    const timer = setInterval(() => setNow(Date.now() / 1000), 250);
    return () => clearInterval(timer);
  }, []);
  const left = view ? Math.max(0, Math.ceil(view.ends - now)) : 0;
  return (
    <FieldRow label={label} value={view && (
      <span className={`code ${left <= 5 ? "ending" : ""}`}>
        <span className="digits" aria-label={[...view.code].join(" ")} role="img">{halves(view.code)}</span>
        <svg className="ring-left" viewBox="0 0 24 24" aria-hidden>
          <circle cx="12" cy="12" r="9" pathLength="100" />
          <circle cx="12" cy="12" r="9" pathLength="100" strokeDasharray={`${(left / view.period) * 100} 100`} />
        </svg>
        <small>{left} s</small>
      </span>
    )}>
      {/* Makes a new code, in case this one just ended. An older version has no button, like its website. */}
      {item.current && <IconButton icon={Copy} label="Copy one-time code" onClick={() => copy(label, () => call("copy_item", { id, what: "code" }))} />}
    </FieldRow>
  );
}

function DeleteForever({ item, onClose, done }: { item: ItemView; onClose: () => void; done: () => void }) {
  const [password, setPassword] = useState("");
  const [forget, setForget] = useState(false);
  const { run, busy, blocked, errorMessage } = useAction();
  const toast = useToast();
  return (
    <Dialog title={`Delete “${item.title}” forever?`} onClose={onClose}>
      <p>This removes the item and its older versions from the vault. It cannot be undone.</p>
      <Form onSubmit={() => run(async () => {
        await call("delete_forever", { id: item.id, password, forget });
        toast(`“${item.title}” is deleted${forget ? ", also from your backups" : ""}.`);
        onClose();
        done();
      })}>
        <Check label="Forget it in every backup too" checked={forget} onChange={setForget}
          hint={forget
            ? "Yaksha rewrites its backups now, and those on other drives when they are connected. It can't reach copies that you or others made, and a drive can keep traces of old files."
            : "Without this, earlier snapshots still hold the item, and you can bring it back from there."} />
        <PasswordField label="Master password" value={password} autoFocus onChange={(event) => setPassword(event.target.value)} />
        {errorMessage}
        <footer>
          <Button onClick={onClose}>Cancel</Button>
          <Button kind="danger" type="submit" busy={busy} disabled={blocked || !password}>Delete forever</Button>
        </footer>
      </Form>
    </Dialog>
  );
}
