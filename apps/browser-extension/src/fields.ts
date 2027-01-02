// Finds where a login or a code goes. It only reads the page.
import type { Places } from "./bindings/Places";

/** The fields of one form. */
export interface Found {
  username?: HTMLInputElement;
  /** Takes the password that somebody has. */
  password?: HTMLInputElement;
  /** Takes a new password. */
  fresh?: HTMLInputElement;
  /** Takes it a second time. */
  again?: HTMLInputElement;
  /** One field, or one for each digit. */
  code: HTMLInputElement[];
}

const TEXT = new Set(["text", "email", "tel", "url", "number"]);
const USER = /user|log.?in|e-?mail|account|identif|benutzer|anmelde|konto|utilis|courriel|correo|usuario|utente|gebruiker/i;
const CODE = /\botp|otp\b|one.?time|\btotp\b|\b[2m]fa\b|two.?factor|2.?step|(verif\w*|auth\w*|security|login|sign.?in|access).?(code|pin|token)|passcode|einmal|(sicherheits|bestätigungs|prüf)code|code de (vérif|sécur)|código de (verif|segur)/i;
const NOT_CODE = /cvv|cvc|csc|card|zip|postal|postcode|coupon|promo|voucher|gift|country|phone|invite|referral/i;
const SIGN_IN = /sign.?in|log.?in|log.?on|anmeld|einlog|connexion|connecter|iniciar sesi|acceder|accedi|entrar|inloggen|zaloguj|войти|ログイン|登录/i;
const OTHER = /subscrib|newsletter|search|abonn|such|sign.?up|register|create|registr|contact/i;
const SUBMIT = "button, [role=button], input[type=submit], input[type=button], input[type=image]";

/** Fields that were passwords. A website can turn one into plain text, to show it. */
const passwords = new WeakSet<HTMLInputElement>();

/** A page's shadow roots, also closed ones. Websites can't do this to ours from their own scripts. */
function shadow(element: Element): ShadowRoot | null {
  if (element.openOrClosedShadowRoot !== undefined) return element.openOrClosedShadowRoot;
  try {
    return globalThis.chrome?.dom?.openOrClosedShadowRoot(element as HTMLElement) ?? element.shadowRoot;
  } catch {
    return element.shadowRoot;
  }
}

/** The document of a frame, if it belongs to the same origin. */
function inside(frame: HTMLIFrameElement): Document | null {
  try {
    return frame.contentDocument;
  } catch {
    return null;
  }
}

/** The page and everything in it that a script may look into. */
export function roots(start: Document | ShadowRoot, skip?: Element, found: (Document | ShadowRoot)[] = []) {
  found.push(start);
  for (const element of start.querySelectorAll("*")) {
    if (element === skip) continue;
    const next = element.localName === "iframe" ? inside(element as HTMLIFrameElement) : shadow(element);
    // Pages that build frames without end are not worth following.
    if (next && found.length < 200) roots(next, skip, found);
  }
  return found;
}

/** The element around this one, also across shadow roots and frames. */
export function around(element: Element): Element | null {
  const root = element.getRootNode();
  return element.assignedSlot ?? element.parentElement
    ?? (root instanceof ShadowRoot || "host" in root ? (root as ShadowRoot).host : (root as Document).defaultView?.frameElement ?? null);
}

/** Whether a person can see this field. */
export function visible(element: HTMLElement): boolean {
  const { width, height, right, bottom } = element.getBoundingClientRect();
  const view = element.ownerDocument.defaultView;
  if (!view || width < 14 || height < 10 || right + view.scrollX <= 0 || bottom + view.scrollY <= 0) return false;
  let opacity = 1;
  let home: Document | null = null;
  for (let part: Element | null = element; part; part = around(part)) {
    // Asks about everything around it, but only in the same document.
    if (part.ownerDocument !== home && !part.checkVisibility({ opacityProperty: true, visibilityProperty: true })) return false;
    home = part.ownerDocument;
    const style = part.ownerDocument.defaultView?.getComputedStyle(part);
    if (!style) return false;
    opacity *= Number(style.opacity);
    if (opacity < 0.2 || /inset\((50|100)%/.test(style.clipPath) || style.clip === "rect(0px, 0px, 0px, 0px)") return false;
    // A box that is folded to nothing hides what is in it.
    if (part !== element && style.overflow !== "visible") {
      const box = part.getBoundingClientRect();
      if (box.width < 2 || box.height < 2) return false;
    }
  }
  return true;
}

const words = (...parts: (string | null | undefined)[]) => parts.filter(Boolean).join(" ").slice(0, 2000);

function about(field: HTMLInputElement) {
  const labels = [...field.labels ?? []].map((label) => label.textContent);
  const named = field.getAttribute("aria-labelledby")?.split(/\s+/).map((id) => (field.getRootNode() as Document).getElementById(id)?.textContent) ?? [];
  return words(field.name, field.id, field.placeholder, field.ariaLabel, ...labels, ...named);
}

type Box = Element | ShadowRoot;

/** Without a form, the smallest box around a field that has a button. */
function box(field: HTMLInputElement): Box {
  if (field.form) return field.form;
  let part: Node | null = field.parentNode;
  while (part && part !== field.ownerDocument.body && part.nodeType !== Node.DOCUMENT_NODE) {
    const now = part as Box;
    if (now.querySelector(SUBMIT)) return now;
    part = "host" in now ? now.host.parentNode : now.parentNode;
  }
  return field.ownerDocument.body;
}

function purpose(group: Box) {
  const buttons = [...group.querySelectorAll<HTMLElement>(`${SUBMIT}, h1, h2, h3, legend`)].slice(0, 20);
  const names = "host" in group ? [] : [group.id, group.getAttribute("name"), group.getAttribute("action"), group.ariaLabel];
  return words(...names, ...buttons.map((button) => button.textContent || (button as HTMLInputElement).value || button.ariaLabel));
}

const tokens = (field: HTMLInputElement) => field.autocomplete.toLowerCase().split(/\s+/);

function isCode(field: HTMLInputElement) {
  if (tokens(field).includes("one-time-code")) return true;
  if (field.maxLength > 0 && (field.maxLength < 4 || field.maxLength > 12)) return false;
  const text = about(field);
  return CODE.test(text) && !NOT_CODE.test(text) && !tokens(field).some((token) => token.startsWith("cc-"));
}

/** Six boxes in a row, one for each digit. */
function boxes(fields: HTMLInputElement[]): HTMLInputElement[] {
  let row: HTMLInputElement[] = [];
  for (const field of [...fields, null]) {
    if (field && (field.maxLength === 1 || tokens(field).includes("one-time-code"))) row.push(field);
    else if (row.length >= 6 && row.length <= 8) return row;
    else row = [];
  }
  return [];
}

function read(group: Box, fields: HTMLInputElement[], path: string): Found | null {
  const row = boxes(fields);
  if (row.length) return { code: row };
  const code = fields.filter((field) => !tokens(field).includes("username") && isCode(field)).slice(0, 1);
  const secret = fields.filter((field) => passwords.has(field) && !code.includes(field) && !tokens(field).some((token) => token.startsWith("cc-")) && !/cvv|cvc|csc/i.test(about(field)));
  const text = fields.filter((field) => !passwords.has(field) && !code.includes(field));
  const isNew = (field: HTMLInputElement) => tokens(field).includes("new-password");
  const current = secret.find((field) => tokens(field).includes("current-password"));
  // Two without a word about them are a new password, typed twice. Three begin with the old one.
  const password = current ?? (secret.some(isNew) || secret.length === 2 ? undefined : secret[0]);
  const fresh = secret.find((field) => field !== password && (isNew(field) || secret.length > 1));
  const again = fresh && secret.slice(secret.indexOf(fresh) + 1).find((field) => field !== password && (isNew(field) || !secret.some(isNew)));
  const first = password ?? fresh;
  if (first) {
    const before = text.filter((field) => field.compareDocumentPosition(first) & Node.DOCUMENT_POSITION_FOLLOWING || field.ownerDocument !== first.ownerDocument);
    const username = text.find((field) => tokens(field).includes("username")) ?? before.findLast((field) => tokens(field).includes("email") || USER.test(about(field))) ?? before.at(-1);
    return { username, password, fresh, again, code };
  }
  if (code.length) return { code };
  if (!text.length || text.length > 2) return null;
  const why = purpose(group);
  const named = text.find((field) => tokens(field).includes("username"));
  const likely = named ?? text.find((field) => field.type === "email" || USER.test(about(field)));
  if (!likely || likely.type === "number") return null;
  if (!named && (OTHER.test(why) || OTHER.test(about(likely)))) return null;
  if (!named && !SIGN_IN.test(why) && !/log-?in|sign-?in|signon|\bsso\b|\bauth/i.test(path)) return null;
  return { username: likely, code };
}

/** The form that matters most: where the user is, or else one that takes a login. */
export function find(page: (Document | ShadowRoot)[], path = location.pathname): Found | null {
  const groups = new Map<Box, HTMLInputElement[]>();
  for (const root of page) {
    for (const field of root.querySelectorAll("input")) {
      if (field.type === "password") passwords.add(field);
      if (!passwords.has(field) && !TEXT.has(field.type) || field.disabled || !visible(field)) continue;
      const group = box(field);
      const fields = groups.get(group);
      if (fields) fields.push(field);
      else groups.set(group, [field]);
    }
  }
  const rank = (found: Found) => {
    const fields = [found.username, found.password, found.fresh, ...found.code];
    const here = fields.some((field) => field && (field.getRootNode() as Document).activeElement === field);
    return Number(here) * 8 + Number(!!found.password) * 4 + Number(found.code.length > 0) * 3 + Number(!!found.username && !found.fresh) * 2;
  };
  const all = [...groups].map(([group, fields]) => read(group, fields, path)).filter((found) => found !== null);
  return all.sort((a, b) => rank(b) - rank(a))[0] ?? null;
}

/** Every field on the page that takes text, in order. */
function inputs(page: (Document | ShadowRoot)[]) {
  const all = page.flatMap((root) => [...root.querySelectorAll("input")]);
  return all.filter((field) => field.type === "password" || TEXT.has(field.type));
}

export const visibleInputs = (page: (Document | ShadowRoot)[]) => inputs(page).filter(visible);

/** How to find a field again on another day: what it is called, and its place among the others. */
export function placeOf(page: (Document | ShadowRoot)[], field: HTMLInputElement): string {
  return JSON.stringify([field.id.slice(0, 100), field.name.slice(0, 100), inputs(page).indexOf(field)]);
}

function at(all: HTMLInputElement[], place: string | null): HTMLInputElement | undefined {
  if (!place) return undefined;
  try {
    const [id, name, index] = JSON.parse(place) as [string, string, number];
    const found = all.find((field) => id && field.id.slice(0, 100) === id)
      ?? all.find((field) => name && field.name.slice(0, 100) === name)
      // The place alone counts only for a field that never had a name.
      ?? (id || name ? undefined : all[index]);
    return found && !found.disabled && visible(found) ? found : undefined;
  } catch {
    return undefined;
  }
}

/** The fields that the user chose, if this page has them. */
export function chosen(page: (Document | ShadowRoot)[], places: Places): Found | null {
  const all = inputs(page);
  const [username, password, code] = [at(all, places.username), at(all, places.password), at(all, places.code)];
  return username || password || code ? { username, password, code: code ? [code] : [] } : null;
}

const SETUP = /authenticat|authentifi|two.?(factor|step)|\b[2m]fa\b|\b(t?otp)\b|\bqr\b/i;

/** Something square on a page that is about codes: perhaps a QR code with a key. */
export function squares(page: (Document | ShadowRoot)[]): Element[] {
  const all = page.filter((root) => root.nodeType === Node.DOCUMENT_NODE ? root === document : root.ownerDocument === document);
  return all.flatMap((root) => [...root.querySelectorAll("img, canvas, svg")]).filter((picture) => {
    const { width, height, left, top, right, bottom } = picture.getBoundingClientRect();
    if (width < 80 || width > 700 || Math.abs(width - height) > width * 0.1) return false;
    if (left < 0 || top < 0 || right > innerWidth || bottom > innerHeight || !picture.checkVisibility()) return false;
    if (picture instanceof HTMLImageElement && !(picture.complete && picture.naturalWidth)) return false;
    let words = `${picture.getAttribute("alt") ?? ""} ${picture.id} ${picture.getAttribute("class") ?? ""} `;
    for (let part: Element | null = picture, i = 0; part && i < 6; part = around(part), i++) words += (part.textContent ?? "").slice(0, 3000);
    return SETUP.test(words);
  });
}

/** Whether this click or key sends the form that a field is in. */
export function sends(event: Event, field: HTMLInputElement): boolean {
  const target = event.composedPath()[0];
  if (!target || !(target as Element).closest) return false;
  const button = (target as Element).closest<HTMLElement>(SUBMIT);
  if (!button || !event.composedPath().includes(box(field))) return false;
  const text = words(button.textContent, (button as HTMLInputElement).value, button.ariaLabel);
  return !/cancel|back|show|hide|abbrech|zurück|anzeig|close|forgot/i.test(text);
}
