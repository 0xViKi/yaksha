import { Plus, WandSparkles, X } from "lucide-react";
import { useEffect, useState } from "react";

import type { Draft } from "../bindings/Draft";
import type { DraftField } from "../bindings/DraftField";
import type { FolderView } from "../bindings/FolderView";
import type { View } from "../bindings/View";
import { call } from "../ipc";
import { Button, Check, Dialog, Field, Form, IconButton, PasswordField, Select, StrengthMeter, TextField, useAction, useStrength, useToast } from "../ui";
import { Generator } from "./Generator";
import { folderOptions } from "./folders";
import { CODE_FIELD, type ItemType, MAIN_FIELD, TYPES } from "./types";

/** Starts a new item where the user is looking. */
function blank(view: View): Draft {
  return {
    id: null,
    revision: 0,
    item_type: view.kind === "type" ? view.value : "login",
    title: "",
    username: "",
    urls: [],
    fields: [],
    notes: "",
    favourite: view.kind === "favourites",
    folder: view.kind === "folder" ? view.value : null,
    tags: view.kind === "tag" ? [view.value] : [],
  };
}

export function Editor(
  { id, view, folders, setUnsaved, close, cancel }: {
    id: string | null;
    view: View;
    folders: FolderView[];
    setUnsaved: (unsaved: boolean) => void;
    close: (id: string) => void;
    cancel: () => void;
  },
) {
  const [draft, setDraft] = useState<Draft | null>(() => (id ? null : blank(view)));
  const [tags, setTags] = useState(() => draft?.tags.join(", ") ?? "");
  const [generating, setGenerating] = useState(false);
  const { run, busy, errorMessage } = useAction();
  const toast = useToast();
  useEffect(() => {
    if (!id) return;
    void run(async () => {
      const draft = await call("edit", { id });
      setDraft(draft);
      setTags(draft.tags.join(", "));
    });
  }, [id, run]);

  const main = MAIN_FIELD[draft?.item_type ?? ""];
  const mainIndex = draft?.fields.findIndex((field) => field.name === main?.name) ?? -1;
  const secret = draft?.fields[mainIndex]?.value ?? "";
  const codeIndex = draft?.fields.findIndex((field) => field.name === CODE_FIELD) ?? -1;
  const strength = useStrength(draft?.item_type === "login" ? secret : "");
  if (!draft) return errorMessage;

  const change = (part: Partial<Draft>) => {
    setDraft({ ...draft, ...part });
    setUnsaved(true);
  };
  const setFields = (fields: DraftField[]) => change({ fields });
  const setMain = (value: string) => {
    if (!main) return;
    const field = { name: main.name, value, concealed: true };
    setFields(mainIndex < 0 ? [field, ...draft.fields] : draft.fields.with(mainIndex, { ...field }));
  };
  const setCode = (value: string) => {
    const field = { name: CODE_FIELD, value, concealed: true };
    if (codeIndex >= 0) setFields(value ? draft.fields.with(codeIndex, field) : draft.fields.toSpliced(codeIndex, 1));
    else if (value) setFields(draft.fields.toSpliced(mainIndex + 1, 0, field));
  };
  const setField = (index: number, part: Partial<DraftField>) => {
    const field = draft.fields[index];
    if (field) setFields(draft.fields.with(index, { ...field, ...part }));
  };
  const note = draft.item_type === "note";
  return (
    <>
    <Form className="editor" onSubmit={() => run(async () => {
      const saved = await call("save", { draft: { ...draft, tags: tags.split(",") } });
      toast(saved.filed ? "Saved." : "Saved, but its folder, tags and favourite mark weren't. Edit it again to retry.");
      close(saved.id);
    })}>
      <h1>{id ? "Edit item" : "New item"}</h1>
      <fieldset className="types">
        <legend>Type</legend>
        {(Object.keys(TYPES) as ItemType[]).map((type) => {
          const { icon: Icon, one } = TYPES[type];
          return (
            <label key={type}>
              <input type="radio" name="type" checked={draft.item_type === type} onChange={() => change({ item_type: type })} />
              <Icon size={18} aria-hidden />{one}
            </label>
          );
        })}
      </fieldset>
      <TextField label="Name" required value={draft.title} autoFocus onChange={(event) => change({ title: event.target.value })} />
      {!note && <TextField label="Username" value={draft.username} onChange={(event) => change({ username: event.target.value })} />}
      {main && (
        <PasswordField label={main.label} value={secret} onChange={(event) => setMain(event.target.value)}
          hint={strength && <StrengthMeter strength={strength} />}
          after={<IconButton icon={WandSparkles} label={`Generate a ${main.label.toLowerCase()}`} onClick={() => setGenerating(true)} />} />
      )}
      {(draft.item_type === "login" || codeIndex >= 0) && (
        <PasswordField label="Key for one-time codes" value={draft.fields[codeIndex]?.value ?? ""} onChange={(event) => setCode(event.target.value)}
          hint="Optional. Paste the key or the otpauth:// link that the website shows beside its QR code. Yaksha then makes the codes, so anyone who opens your vault has both your password and your codes. If a website refuses them, check your computer's clock." />
      )}
      {!note && (
        <Field label="Websites" hint="One on each line.">
          {(id, hintId) => (
            <textarea id={id} aria-describedby={hintId} className="input" rows={Math.max(1, draft.urls.length)} spellCheck={false}
              value={draft.urls.join("\n")} onChange={(event) => change({ urls: event.target.value.split("\n") })} />
          )}
        </Field>
      )}

      {draft.fields.map((field, index) => index !== mainIndex && index !== codeIndex && (
        <fieldset key={index} className="inner extra-field">
          <legend className="only-heard">Extra field {field.name}</legend>
          <TextField label="Field name" value={field.name} onChange={(event) => setField(index, { name: event.target.value })} />
          {field.concealed
            ? <PasswordField label="Value" value={field.value} onChange={(event) => setField(index, { value: event.target.value })} />
            : <TextField label="Value" value={field.value} onChange={(event) => setField(index, { value: event.target.value })} />}
          <Check label="Keep hidden" checked={field.concealed} onChange={(concealed) => setField(index, { concealed })} />
          <IconButton icon={X} label={`Remove field ${field.name}`} onClick={() => setFields(draft.fields.toSpliced(index, 1))} />
        </fieldset>
      ))}
      <Button icon={Plus} onClick={() => setFields([...draft.fields, { name: "", value: "", concealed: true }])}>Add a field</Button>

      <Field label="Notes">
        {(id) => (
          <textarea id={id} className="input" rows={note ? 12 : 4} spellCheck={false} value={draft.notes}
            onChange={(event) => change({ notes: event.target.value })} />
        )}
      </Field>
      <div className="two">
        <Select label="Folder" value={draft.folder ?? ""} options={folderOptions(folders, "No folder")}
          onChange={(folder) => change({ folder: folder || null })} />
        <TextField label="Tags" hint="Separate tags with commas." value={tags} onChange={(event) => {
          setTags(event.target.value);
          setUnsaved(true);
        }} />
      </div>
      <Check label="Favourite" checked={draft.favourite} onChange={(favourite) => change({ favourite })} />
      {errorMessage}
      <div className="actions sticky">
        <Button kind="primary" type="submit" busy={busy} disabled={!draft.title.trim()}>Save</Button>
        <Button onClick={cancel}>Cancel</Button>
      </div>
    </Form>
      {generating && main && (
        <Dialog title={`Generate a ${main.label.toLowerCase()}`} onClose={() => setGenerating(false)}>
          <Generator use={(text) => {
            setMain(text);
            setGenerating(false);
          }} />
        </Dialog>
      )}
    </>
  );
}
