// Controls shared by every screen.
import { Eye, EyeOff, LoaderCircle, type LucideIcon, TriangleAlert, X } from "lucide-react";
import {
  type ComponentProps,
  createContext,
  type FormEvent,
  type ReactNode,
  useCallback,
  useContext,
  useEffect,
  useId,
  useRef,
  useState,
} from "react";

import type { AppError } from "./bindings/AppError";
import type { Strength } from "./bindings/Strength";
import { asError, call } from "./ipc";

type ButtonProps = ComponentProps<"button"> & {
  kind?: "primary" | "plain" | "danger" | "link";
  icon?: LucideIcon;
  busy?: boolean;
};

export function Button({ kind = "plain", icon: Icon, busy, children, ...rest }: ButtonProps) {
  return (
    <button type="button" {...rest} className={`button ${kind} ${rest.className ?? ""}`}
      disabled={rest.disabled || busy}>
      {busy ? <LoaderCircle className="spin" size={18} aria-hidden /> : Icon && <Icon size={18} aria-hidden />}
      <span>{children}</span>
    </button>
  );
}

/** A button with only an icon. Its label is read aloud and shown as a tooltip. */
export function IconButton(
  { icon: Icon, label, filled, ...rest }: ComponentProps<"button"> & { icon: LucideIcon; label: string; filled?: boolean },
) {
  return (
    <button type="button" aria-label={label} title={label} {...rest} className={`icon-button ${rest.className ?? ""}`}>
      <Icon size={20} aria-hidden fill={filled ? "currentColor" : "none"} />
    </button>
  );
}

export function Field(
  { label, hint, children }: { label: string; hint?: ReactNode; children: (id: string, hintId?: string) => ReactNode },
) {
  const id = useId();
  return (
    <div className="field">
      <label htmlFor={id}>{label}</label>
      {children(id, hint ? `${id}-hint` : undefined)}
      {hint && <div className="hint" id={`${id}-hint`}>{hint}</div>}
    </div>
  );
}

export function TextField({ label, hint, ...rest }: ComponentProps<"input"> & { label: string; hint?: ReactNode }) {
  return (
    <Field label={label} hint={hint}>
      {(id, hintId) => (
        <input type="text" autoComplete="off" spellCheck={false} {...rest} id={id} aria-describedby={hintId}
          className="input" />
      )}
    </Field>
  );
}

export function PasswordField(
  { label, hint, after, ...rest }: ComponentProps<"input"> & { label: string; hint?: ReactNode; after?: ReactNode },
) {
  const [shown, setShown] = useState(false);
  return (
    <Field label={label} hint={hint}>
      {(id, hintId) => (
        <div className="input-row">
          <input {...rest} id={id} aria-describedby={hintId} type={shown ? "text" : "password"} autoComplete="off"
            spellCheck={false} className="input secret" />
          <IconButton icon={shown ? EyeOff : Eye} label={`${shown ? "Hide" : "Show"} ${label.toLowerCase()}`}
            onClick={() => setShown(!shown)} />
          {after}
        </div>
      )}
    </Field>
  );
}

export function Select<T extends string | number>(
  { label, hint, value, options, onChange }: {
    label: string;
    hint?: ReactNode;
    value: T;
    options: [T, string][];
    onChange: (value: T) => void;
  },
) {
  return (
    <Field label={label} hint={hint}>
      {(id, hintId) => (
        <select id={id} aria-describedby={hintId} className="input" value={value}
          onChange={(event) => {
            const option = options[event.target.selectedIndex];
            if (option) onChange(option[0]);
          }}>
          {options.map(([value, name]) => <option key={value} value={value}>{name}</option>)}
        </select>
      )}
    </Field>
  );
}

export function Check(
  { label, hint, checked, onChange }: { label: string; hint?: ReactNode; checked: boolean; onChange: (on: boolean) => void },
) {
  const id = useId();
  return (
    <div className="check">
      <input id={id} type="checkbox" checked={checked} aria-describedby={hint ? `${id}-hint` : undefined}
        onChange={(event) => onChange(event.target.checked)} />
      <div>
        <label htmlFor={id}>{label}</label>
        {hint && <div className="hint" id={`${id}-hint`}>{hint}</div>}
      </div>
    </div>
  );
}

const STRENGTHS: Record<Strength, string> = {
  very_weak: "Very easy to guess",
  weak: "Easy to guess",
  fair: "Fair",
  strong: "Strong",
  very_strong: "Very strong",
};

/** Five bars and a word, so that it does not depend on colour. */
export function StrengthMeter({ strength }: { strength: Strength }) {
  const level = Object.keys(STRENGTHS).indexOf(strength) + 1;
  return (
    <div className={`strength ${level < 3 ? "low" : level < 4 ? "" : "high"}`}>
      <span aria-hidden>{[1, 2, 3, 4, 5].map((bar) => <i key={bar} className={bar <= level ? "on" : ""} />)}</span>
      {STRENGTHS[strength]}
    </div>
  );
}

/** Estimates while typing, without a call for every letter. */
export function useStrength(password: string): Strength | null {
  const [strength, setStrength] = useState<Strength | null>(null);
  useEffect(() => {
    if (!password) return setStrength(null);
    let current = true;
    const timer = setTimeout(async () => {
      const result = await call("strength", { password });
      if (current) setStrength(result);
    }, 150);
    return () => {
      current = false;
      clearTimeout(timer);
    };
  }, [password]);
  return strength;
}

export function Message({ kind = "warning", children }: { kind?: "warning" | "info"; children: ReactNode }) {
  return (
    <div className={`message ${kind}`} role={kind === "warning" ? "alert" : undefined}>
      {kind === "warning" && <TriangleAlert size={20} aria-hidden />}
      <div>{children}</div>
    </div>
  );
}

/** Runs one action at a time, and keeps its error and how long to wait after it. */
export function useAction() {
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<AppError | null>(null);
  const [wait, setWait] = useState(0);
  useEffect(() => {
    if (wait <= 0) return;
    const timer = setTimeout(() => setWait(wait - 1), 1000);
    return () => clearTimeout(timer);
  }, [wait]);
  const run = useCallback(async (action: () => Promise<unknown>) => {
    setBusy(true);
    setError(null);
    try {
      await action();
    } catch (cause) {
      const error = asError(cause);
      setError(error);
      setWait(error.wait ?? 0);
    } finally {
      setBusy(false);
    }
  }, []);
  const shown = error?.code === "wait" && wait === 0 ? null : error;
  return {
    run,
    busy,
    blocked: busy || wait > 0,
    error: shown,
    errorMessage: shown && <Message>{shown.code === "wait" ? `Too many wrong tries. Wait ${wait} s.` : shown.message}</Message>,
  };
}

/** A form that never reloads the page. */
export function Form({ onSubmit, ...rest }: Omit<ComponentProps<"form">, "onSubmit"> & { onSubmit: () => void }) {
  return (
    <form {...rest} onSubmit={(event: FormEvent) => {
      event.preventDefault();
      onSubmit();
    }} />
  );
}

export function Dialog(
  { title, wide, onClose, children }: { title: string; wide?: boolean; onClose: () => void; children: ReactNode },
) {
  const ref = useRef<HTMLDialogElement>(null);
  const id = useId();
  useEffect(() => {
    const dialog = ref.current;
    const before = document.activeElement;
    dialog?.showModal();
    return () => {
      dialog?.close();
      if (before instanceof HTMLElement) before.focus();
    };
  }, []);
  return (
    <dialog ref={ref} className={wide ? "wide" : undefined} aria-labelledby={id}
      onCancel={(event) => {
        event.preventDefault();
        onClose();
      }}>
      <header>
        <h2 id={id}>{title}</h2>
        <IconButton icon={X} label="Close" onClick={onClose} />
      </header>
      {children}
    </dialog>
  );
}

type Question = { title: string; text: ReactNode; yes: string; danger?: boolean; action: () => unknown };

/** Asks before a step that removes something. */
export function Confirm({ title, text, yes, danger, action, onClose }: Question & { onClose: () => void }) {
  const { run, busy, errorMessage } = useAction();
  return (
    <Dialog title={title} onClose={onClose}>
      <p>{text}</p>
      {errorMessage}
      <footer>
        <Button onClick={onClose}>Cancel</Button>
        <Button kind={danger ? "danger" : "primary"} busy={busy} onClick={() => run(async () => {
          await action();
          onClose();
        })}>{yes}</Button>
      </footer>
    </Dialog>
  );
}

// Short messages at the bottom of the window

const ToastContext = createContext<(text: string) => void>(() => {});
export const useToast = () => useContext(ToastContext);

export function ToastProvider({ children }: { children: ReactNode }) {
  const [toast, setToast] = useState<{ text: string; key: number } | null>(null);
  const show = useCallback((text: string) => setToast({ text, key: Date.now() }), []);
  useEffect(() => {
    if (!toast) return;
    const timer = setTimeout(() => setToast(null), 5000);
    return () => clearTimeout(timer);
  }, [toast]);
  return (
    <ToastContext value={show}>
      {children}
      <div className="toasts" role="status">{toast && <div key={toast.key} className="toast">{toast.text}</div>}</div>
    </ToastContext>
  );
}

/** Copies through Rust and says when the clipboard will be cleared. */
export function useCopy() {
  const toast = useToast();
  return useCallback(async (label: string, copy: () => Promise<number | null>) => {
    try {
      const seconds = await copy();
      toast(seconds ? `${label} copied. The clipboard clears in ${seconds} s.` : `${label} copied. It stays until you lock the vault.`);
    } catch (error) {
      toast(asError(error).message);
    }
  }, [toast]);
}
