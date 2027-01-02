// Controls shared by every screen.
import { Check as Tick, ChevronDown, Eye, EyeOff, LoaderCircle, type LucideIcon, TriangleAlert, X } from "lucide-react";
import {
  type ComponentProps,
  createContext,
  type FormEvent,
  type ReactNode,
  useCallback,
  useContext,
  useEffect,
  useId,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
} from "react";

import type { AppError } from "./bindings/AppError";
import type { Strength } from "./bindings/Strength";
import { asError, call } from "./ipc";
import { Plate } from "./motion";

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

type PanelProps = Omit<ComponentProps<"section">, "ref"> & {
  as?: "section" | "main" | "nav" | "header" | "li" | "div";
  /** Classes of the part that holds the content, which may scroll. */
  inside?: string;
};

/** A lit surface. Its edge and its glow are drawn on layers of their own, so that scrolling doesn't move them. */
export function Panel({ as: Tag = "section", inside, className = "", children, ...rest }: PanelProps) {
  return (
    <Tag {...(rest as object)} className={`panel ${className}`}>
      <div className={`inside ${inside ?? ""}`}>{children}</div>
    </Tag>
  );
}

/** One of a few choices, all in view. */
export function Segments<T extends string>(
  { label, hint, value, options, onChange, hideLabel }: {
    label: string;
    hint?: ReactNode;
    value: T;
    options: [T, ReactNode][];
    onChange: (value: T) => void;
    hideLabel?: boolean;
  },
) {
  const id = useId();
  return (
    <fieldset className="segments" aria-describedby={hint ? `${id}-hint` : undefined}>
      <legend className={hideLabel ? "only-heard" : undefined}>{label}</legend>
      <div style={{ "--n": options.length, "--at": options.findIndex(([option]) => option === value) } as React.CSSProperties}>
        {options.map(([option, name]) => (
          <label key={option}>
            <input type="radio" name={id} checked={option === value} onChange={() => onChange(option)} />
            {option === value && <Plate group={id} />}
            <span>{name}</span>
          </label>
        ))}
      </div>
      {hint && <p className="hint" id={`${id}-hint`}>{hint}</p>}
    </fieldset>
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

export function TextField({ label, hint, className = "input", ...rest }: ComponentProps<"input"> & { label: string; hint?: ReactNode }) {
  return (
    <Field label={label} hint={hint}>
      {(id, hintId) => (
        <input type="text" autoComplete="off" spellCheck={false} {...rest} id={id} aria-describedby={hintId}
          className={className} />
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
  const field = useRef<HTMLButtonElement>(null);
  const [open, setOpen] = useState(false);
  const now = options.findIndex(([option]) => option === value);
  return (
    <Field label={label} hint={hint}>
      {(id, hintId) => (
        <>
          <button ref={field} type="button" id={id} role="combobox" aria-haspopup="listbox" aria-expanded={open} aria-describedby={hintId}
            className="input drop-field" onClick={() => setOpen(!open)}
            onKeyDown={(event) => {
              if (!open && /^Arrow(Up|Down)$/.test(event.key)) {
                event.preventDefault();
                setOpen(true);
              }
            }}>
            <span>{options[now]?.[1]}</span><ChevronDown size={18} aria-hidden />
          </button>
          {open && (
            <Drop at={field} names={options.map(([, name]) => ({ name }))} chosen={now} onClose={() => setOpen(false)}
              onChoose={(i) => onChange(options[i]![0])} />
          )}
        </>
      )}
    </Field>
  );
}

export type Choice = { name: string; icon?: LucideIcon; keys?: string; danger?: boolean; line?: boolean };

/** A list that unfolds from a field, or from a point for the right button. Above every dialog, and never cut off. */
export function Drop(
  { at, names, chosen, onChoose, onClose }: {
    at: React.RefObject<HTMLElement | null> | { x: number; y: number };
    names: Choice[];
    /** Left out for a menu of actions. */
    chosen?: number;
    onChoose: (i: number) => void;
    onClose: () => void;
  },
) {
  const box = useRef<HTMLDivElement>(null);
  const [here, setHere] = useState(Math.max(0, chosen ?? 0));
  const typed = useRef({ text: "", when: 0 });
  const menu = chosen === undefined;
  const closing = useRef(onClose);
  closing.current = onClose;
  useLayoutEffect(() => {
    const element = box.current;
    if (!element) return;
    const before = document.activeElement;
    element.showPopover();
    const place = () => {
      const field = "current" in at ? at.current?.getBoundingClientRect() : null;
      const anchor = field ?? { left: (at as { x: number }).x, top: (at as { y: number }).y, bottom: (at as { y: number }).y, width: 0 };
      if (field) element.style.width = `${Math.max(field.width, 160)}px`;
      const { offsetHeight: height, offsetWidth: width } = element;
      const above = anchor.bottom + height + 8 > innerHeight && anchor.top > innerHeight - anchor.bottom;
      element.dataset.above = String(above);
      element.style.left = `${Math.max(8, Math.min(anchor.left, innerWidth - width - 8))}px`;
      element.style.top = `${Math.max(8, above ? anchor.top - height - 4 : anchor.bottom + 4)}px`;
    };
    place();
    element.querySelector("[data-here=true]")?.scrollIntoView({ block: "center" });
    element.focus({ preventScroll: true });
    const away = (event: Event) => {
      const target = event.target as Node;
      if (!element.contains(target) && !("current" in at && at.current?.contains(target))) closing.current();
    };
    document.addEventListener("pointerdown", away, true);
    window.addEventListener("resize", place);
    // A list that was still gliding when the menu opened must not close it.
    const scrolls = setTimeout(() => document.addEventListener("scroll", away, true), 200);
    return () => {
      clearTimeout(scrolls);
      document.removeEventListener("pointerdown", away, true);
      window.removeEventListener("resize", place);
      document.removeEventListener("scroll", away, true);
      if (before instanceof HTMLElement) before.focus({ preventScroll: true });
    };
  }, [at]);
  const go = (i: number) => {
    setHere(i);
    requestAnimationFrame(() => box.current?.querySelector("[data-here=true]")?.scrollIntoView({ block: "nearest" }));
  };
  const choose = (i: number) => {
    onClose();
    onChoose(i);
  };
  return (
    <div ref={box} popover="manual" className={`drop ${menu ? "menu" : ""}`} tabIndex={-1} role={menu ? "menu" : "listbox"}
      onKeyDown={(event) => {
        event.stopPropagation();
        const last = names.length - 1;
        const moves: Record<string, number> = { ArrowDown: here === last ? 0 : here + 1, ArrowUp: here ? here - 1 : last, Home: 0, End: last };
        const to = moves[event.key];
        if (to !== undefined) go(to);
        else if (event.key === "Enter" || event.key === " ") choose(here);
        else if (event.key === "Escape" || event.key === "Tab") onClose();
        else if (event.key.length === 1 && !event.ctrlKey && !event.metaKey) {
          const now = performance.now();
          typed.current = { text: (now - typed.current.when < 700 ? typed.current.text : "") + event.key.toLowerCase(), when: now };
          const found = names.findIndex(({ name }) => name.toLowerCase().startsWith(typed.current.text));
          if (found >= 0) go(found);
        } else return;
        event.preventDefault();
      }}>
      <div className="drop-list">
        {names.map(({ name, icon: Icon, keys, danger, line }, i) => (
          <div key={name} role={menu ? "menuitem" : "option"} aria-selected={menu ? undefined : i === chosen} data-here={i === here}
            className={`${danger ? "danger" : ""} ${line ? "line" : ""}`} onPointerMove={() => i !== here && setHere(i)} onClick={() => choose(i)}>
            {Icon && <Icon size={18} aria-hidden />}
            <span>{name}</span>
            {keys && <kbd>{keys}</kbd>}
            {i === chosen && <Tick size={18} aria-hidden />}
          </div>
        ))}
      </div>
    </div>
  );
}

export function Check(
  { label, hint, checked, onChange }: { label: string; hint?: ReactNode; checked: boolean; onChange: (on: boolean) => void },
) {
  const id = useId();
  return (
    <div className="check">
      <input id={id} type="checkbox" className="switch" checked={checked} aria-describedby={hint ? `${id}-hint` : undefined}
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

/** Opens a dialog over everything, and gives the focus back afterwards. */
export function useModal() {
  const ref = useRef<HTMLDialogElement>(null);
  useEffect(() => {
    const dialog = ref.current;
    const before = document.activeElement;
    dialog?.showModal();
    return () => {
      dialog?.close();
      if (before instanceof HTMLElement) before.focus();
    };
  }, []);
  return ref;
}

export function Dialog(
  { title, wide, onClose, children }: { title: string; wide?: boolean; onClose: () => void; children: ReactNode },
) {
  const ref = useModal();
  const id = useId();
  return (
    <dialog ref={ref} className={wide ? "wide" : undefined} aria-labelledby={id}
      onCancel={(event) => {
        event.preventDefault();
        onClose();
      }}>
      {/* Not the header of the page. */}
      <header role="presentation">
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

// Short messages at the bottom of the window, and the line that burns until the clipboard is cleared

type Burn = { what: string; seconds: number; key: number };
type Toasts = { show: (text: string, burn?: Omit<Burn, "key">) => void; burn: Burn | null };
const ToastContext = createContext<Toasts>({ show: () => {}, burn: null });
export const useToast = () => useContext(ToastContext).show;

export function ToastProvider({ children }: { children: ReactNode }) {
  const [toast, setToast] = useState<{ text: string; key: number } | null>(null);
  const [burn, setBurn] = useState<Burn | null>(null);
  const show = useCallback((text: string, burn?: Omit<Burn, "key">) => {
    const key = performance.now();
    setToast({ text, key });
    if (burn) setBurn({ ...burn, key });
  }, []);
  useEffect(() => {
    if (!toast) return;
    const timer = setTimeout(() => setToast(null), 5000);
    return () => clearTimeout(timer);
  }, [toast]);
  useEffect(() => {
    if (!burn) return;
    const timer = setTimeout(() => setBurn(null), burn.seconds * 1000);
    return () => clearTimeout(timer);
  }, [burn]);
  const value = useMemo(() => ({ show, burn }), [show, burn]);
  return (
    <ToastContext value={value}>
      {children}
      <div className="toasts" role="status">{toast && <div key={toast.key} className="toast"><Tick size={18} aria-hidden />{toast.text}</div>}</div>
    </ToastContext>
  );
}

/** What was copied last, while the clipboard still holds it. */
export const useBurning = () => useContext(ToastContext).burn?.what;

/** Shows how long the clipboard still holds what was copied here, or anything if `what` is left out. */
export function Fuse({ what }: { what?: string }) {
  const { burn } = useContext(ToastContext);
  if (!burn || (what && what !== burn.what)) return null;
  return <i key={burn.key} className="fuse" aria-hidden style={{ animationDuration: `${burn.seconds}s` }} />;
}

/** Copies through Rust and says when the clipboard will be cleared. `what` tells `Fuse` which button it was. */
export function useCopy() {
  const toast = useToast();
  return useCallback(async (label: string, copy: () => Promise<number | null>, what = label) => {
    try {
      const seconds = await copy();
      toast(
        seconds ? `${label} copied. The clipboard clears in ${seconds} s.` : `${label} copied. It stays until you lock the vault.`,
        seconds ? { what, seconds } : undefined,
      );
    } catch (error) {
      toast(asError(error).message);
    }
  }, [toast]);
}
