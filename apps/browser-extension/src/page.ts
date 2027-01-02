// Runs in every website. It finds fields, shows the bar and fills. It knows no secret before a click in the bar.
import type { Login } from "./bindings/Login";
import { Bar, type Click, type Face } from "./bar";
import type { Places } from "./bindings/Places";
import { chosen, find, type Found, placeOf, roots, sends, squares, visibleInputs } from "./fields";
import { dialogAround, fill, type Step, undo } from "./fill";
import { type FromPage, now, type PageAsk, type PageReply, type PageView, type Seen, type ToPage } from "./wire";

/** Milliseconds between two looks at a page that changes, and until the bar leaves. */
const REST = 400;
const LEAVES = 4000;
/** Seconds that a code must still last to be filled. */
const WORTH = 3;

interface Code {
  login: string;
  code: string;
  ends: number;
  period: number;
}

let view: PageView = { state: "off", look: null, logins: [], near: [], places: null, offer: null };
let port: chrome.runtime.Port | null = null;
let next = 1;
const waiting = new Map<number, (reply: PageReply) => void>();

let found: Found | null = null;
let seen = "";
let looked = false;
/** The password field that somebody typed into. */
let typing: HTMLInputElement | null = null;
/** Values that came from Yaksha. */
const filled = new WeakMap<HTMLInputElement, string>();
/** Fields that got what they need. */
let finished = new WeakSet<HTMLInputElement>();
/** Fields that somebody typed into before they were found. */
const known = new WeakSet<HTMLInputElement>();
/** The user closed the bar. */
let closed = false;
/** The user clicked into a login field, so the bar may say that the vault is locked. */
let wanted = false;
let code: Code | null = null;
/** Something for a few seconds, such as the message after filling. */
let note: { face: Face; click: (click: Click) => void } | null = null;
let noteTimer = 0;
let busy = false;
/** The user points at the fields, one after the other. */
let picking: { want: keyof Places; places: Places } | null = null;
/** The page shows a key for one-time codes that the app has read. */
let key = false;
/** Pictures that were looked at, and how often. */
const pictures = new WeakMap<Element, number>();

const bar = new Bar(clicked);

// The background

const alive = () => !!chrome.runtime?.id;

function connect() {
  if (port || !alive()) return;
  const mine = chrome.runtime.connect({ name: "page" });
  port = mine;
  mine.onMessage.addListener(hear);
  mine.onDisconnect.addListener(() => {
    void chrome.runtime?.lastError;
    if (port !== mine) return;
    port = null;
    for (const answer of waiting.values()) answer({ type: "failed", message: "Yaksha isn't connected." });
    waiting.clear();
    view = { ...view, state: "off", logins: [], near: [], places: null, offer: null };
    update();
    if (!alive()) stop();
  });
  seen = "";
  tell();
}

function send(message: FromPage) {
  connect();
  try {
    port?.postMessage(message);
  } catch {
    port = null;
  }
}

function ask(ask: PageAsk): Promise<PageReply> {
  return new Promise((resolve) => {
    const id = next++;
    connect();
    if (!port) return resolve({ type: "failed", message: "Reload this page to use Yaksha." });
    waiting.set(id, resolve);
    send({ type: "ask", id, ask });
  });
}

function hear(message: ToPage) {
  switch (message.type) {
    case "view":
      view = message.view;
      later();
      if (view.state !== "open") {
        code = null;
        key = false;
        picking = null;
      }
      if (view.state !== "off") void loadFonts();
      update();
      break;
    case "reply":
      waiting.get(message.id)?.(message.reply);
      waiting.delete(message.id);
      break;
    case "focus":
      closed = false;
      wanted = true;
      finished = new WeakSet();
      update();
      bar.focus();
      break;
    case "scan":
      scanForUser();
      break;
    case "generate":
      scan();
      void attempt(() => ask({ type: "generate", username: found?.username?.value.trim() ?? "" }));
      break;
    case "made":
      fillMade(message.login);
  }
}

let fonts = false;
async function loadFonts() {
  if (fonts || !found && !view.offer) return;
  fonts = true;
  const reply = await ask({ type: "fonts" });
  if (reply.type !== "fonts") return;
  // Made from bytes, so the website's rules about fonts don't matter.
  const names = [["Yaksha head", "600"], ["Yaksha text", "400"], ["Yaksha text", "600"], ["Yaksha secret", "500"]] as const;
  for (const [i, [name, weight]] of names.entries()) {
    const bytes = Uint8Array.from(atob(reply.fonts[i]!), (letter) => letter.charCodeAt(0));
    document.fonts.add(new FontFace(name, bytes, { weight }));
  }
  await document.fonts.ready;
  bar.measure();
}

// What is on the page

const watched = new WeakSet<Node>();
const changes = new MutationObserver(() => later());
let timer = 0;
let cost = 0;
function later() {
  // A page that changes all the time is looked at less often, the longer a look takes.
  timer ||= window.setTimeout(scan, Math.max(REST, cost * 20));
}

function scan() {
  clearTimeout(timer);
  timer = 0;
  const start = performance.now();
  const page = roots(document, bar.host);
  for (const root of page) {
    if (watched.has(root)) continue;
    watched.add(root);
    changes.observe(root, { childList: true, subtree: true, attributes: true, attributeFilter: ["class", "style", "hidden", "type", "disabled", "open"] });
    root.addEventListener("submit", (event) => event.isTrusted && submitted(), true);
    root.addEventListener("click", (event) => pressed(event), true);
    root.addEventListener("pointerdown", (event) => touched(event), true);
    root.addEventListener("keydown", (event) => keyed(event as KeyboardEvent), true);
    root.addEventListener("input", (event) => typed(event), true);
    // Frames load again.
    root.addEventListener("load", () => later(), true);
  }
  found = view.places && chosen(page, view.places) || find(page);
  looked = true;
  cost = performance.now() - start;
  tell();
  if (found) void (view.state !== "off" && loadFonts());
  if (bar.shown) bar.return(place());
  void readKey(squares(page));
  update();
}

const inPage = (field: HTMLInputElement | null) => !!field?.isConnected && field.checkVisibility();

function tell() {
  const still = inPage(typing);
  const now: Seen = {
    login: found?.password || found?.username && !found.fresh ? "login" : found?.fresh ? "signup" : "none",
    password: !!found?.password || !!found?.fresh || still,
    code: !!found?.code.length,
  };
  const text = JSON.stringify(now);
  if (!looked || text === seen || !port) return;
  seen = text;
  send({ type: "seen", seen: now });
}

const fields = () => found ? [found.username, found.password, found.fresh, found.again, ...found.code].filter((field) => !!field) : [];
const field = (event: Event) => fields().find((field) => field === event.composedPath()[0]);

/** The user wants to sign in here. */
function touched(event: Event) {
  if (!event.isTrusted) return;
  if (picking) return pick(event);
  if (!field(event)) return;
  const back = closed || !wanted || finished.has(field(event)!);
  closed = false;
  wanted = true;
  finished.delete(field(event)!);
  if (found?.password) finished.delete(found.password);
  if (!back || note) return;
  send({ type: "refresh" });
  update();
}

function typed(event: Event) {
  if (!event.isTrusted) return;
  const target = event.composedPath()[0] as HTMLInputElement;
  // Somebody may type before the next look at the page.
  if (target.localName === "input" && !field(event) && !known.has(target)) {
    known.add(target);
    scan();
  }
  if (target === found?.password || target === found?.fresh) typing = target;
}

function keyed(event: KeyboardEvent) {
  if (!event.isTrusted || !field(event)) return;
  if (event.key === "Enter") submitted();
  else if (event.key.length === 1) touched(event);
}

function pressed(event: Event) {
  const first = found?.password ?? found?.fresh ?? found?.username;
  if (event.isTrusted && first && sends(event, first)) submitted();
  // Pages often open their login form after a click.
  later();
}

/** Somebody sends the form. The background keeps what is in it for two minutes, to offer to save it. */
function submitted() {
  if (!found || view.state === "off") return;
  const field = found.fresh ?? found.password;
  const username = found.username?.value.trim() ?? "";
  const password = field?.value ?? "";
  if (field && (!password || filled.get(field) === password) || !field && !username) return;
  typing = field ?? null;
  send({ type: "typed", username, password, signup: !!found.fresh && !found.password });
}

// The bar

const place = () => dialogAround(fields()[0]) ?? document.documentElement;
const who = (login: Login) => login.username || login.title;
const plain = () => location.protocol === "http:" && !["localhost", "127.0.0.1", "[::1]"].includes(location.hostname);

/** What the page needs now. */
function need(): "login" | "code" | null {
  if (!found || closed) return null;
  const first = found.password ?? (found.fresh ? undefined : found.username);
  if (first && !finished.has(first) && (!first.value || filled.get(first) !== first.value)) return "login";
  return found.code[0] && !finished.has(found.code[0]) ? "code" : null;
}

const rows = (logins: Login[]) => logins.length > 1
  ? logins.map(({ id, title, username }) => ({ id, title, text: username || "No username" }))
  : undefined;

/** What the bar is for now. A login that somebody just typed comes before filling another one. */
function mode(): "locked" | "key" | "code" | "offer" | "login" | "near" | null {
  const wants = need();
  if (view.state === "locked") return wants && wanted ? "locked" : null;
  if (view.state !== "open") return null;
  const able = logins().length > 0;
  if (key && !closed && view.logins.length) return "key";
  if (wants === "code" && able) return "code";
  if (view.offer) return "offer";
  if (wants !== "login") return null;
  return able ? "login" : view.near.length ? "near" : null;
}

function face(): Face | null {
  if (note) return note.face;
  if (picking) {
    const title = { username: "Click the username field", password: "Click the password field", code: "Click the field for the code" }[picking.want];
    return { title, text: "Or skip it if there is none", act: { name: "Skip", lit: false } };
  }
  const what = mode();
  const able = logins();
  const [first] = able;
  if (what === "locked") return { title: "Vault locked", text: "Unlock to see your logins", shut: true, act: { name: "Unlock", lit: true } };
  const [near] = view.near;
  if (what === "near" && near) {
    return near.kinship === "related"
      ? { title: near.login.title, text: `Saved for ${near.site}`, act: { name: "Use here", lit: true, busy } }
      : { title: `This is not ${near.site}`, text: "It only looks like it. Nothing is filled.", sign: "warn" };
  }
  if (what === "key" && first) {
    return { title: first.has_code ? "Replace its code?" : "Add its codes?", text: who(first), act: { name: first.has_code ? "Replace" : "Add", lit: true, busy }, rows: rows(able) };
  }
  if (what === "login" && first) {
    const text = first.username || "No username";
    return { title: first.title, text: plain() ? `Not encrypted. ${text}` : text, small: !plain(), act: { name: "Fill", lit: true, busy }, rows: rows(able) };
  }
  if (what === "code" && first) {
    if (code?.login !== first.id) {
      void watchCode(first.id);
      return null;
    }
    const left = Math.max(0, Math.ceil(code.ends - now()));
    const middle = Math.ceil(code.code.length / 2);
    return {
      title: `${code.code.slice(0, middle)} ${code.code.slice(middle)}`, text: `${who(first)}, ${left} s left`, code: true, small: true,
      left: left / code.period, act: { name: busy ? "Wait" : "Fill", lit: true, busy }, rows: rows(able),
    };
  }
  const { offer } = view;
  if (what === "offer" && offer) {
    return { title: offer.update ? "Update this login?" : "Save this login?", text: `${offer.username || offer.title}${offer.site === location.host ? "" : ` on ${offer.site}`}`, act: { name: offer.update ? "Update" : "Save", lit: true, busy } };
  }
  return null;
}

/** The logins that have what the page needs. */
function logins() {
  if (key) return view.logins;
  const wants = need();
  if (wants === "code") return view.logins.filter((login) => login.has_code);
  return view.logins.filter((login) => found?.password ? login.has_password : login.username);
}

function update() {
  const now = face();
  if (now) bar.show(now, view.look, place());
  else bar.hide();
  if (need() !== "code" || view.state !== "open") code = null;
}

let fetching = "";
async function watchCode(login: string) {
  if (fetching === login) return;
  fetching = login;
  const reply = await ask({ type: "code", login, fill: false });
  fetching = "";
  if (reply.type !== "code" || need() !== "code") return;
  code = { login, ...reply };
  update();
  tick();
}

let ticking = 0;
function tick() {
  clearTimeout(ticking);
  if (!code) return;
  if (now() >= code.ends) {
    // The old one stays until the new one is there.
    void watchCode(code.login);
    return;
  }
  update();
  ticking = window.setTimeout(tick, 1000 - Date.now() % 1000 + 5);
}

function say(face: Face, click: (click: Click) => void = () => {}, stays = LEAVES) {
  clearTimeout(noteTimer);
  note = { face, click };
  noteTimer = window.setTimeout(() => {
    // Not while somebody reads it with the keyboard.
    if (bar.focused) say(face, click, stays);
    else silence();
  }, stays);
  update();
}

function silence() {
  clearTimeout(noteTimer);
  note = null;
  update();
}

function clicked(click: Click) {
  if (note) {
    if (click.type === "close") silence();
    else note.click(click);
    return;
  }
  if (picking) return click.type === "close" ? stopPicking() : picked(null);
  const what = mode();
  if (click.type === "close") {
    if (what === "offer") void ask({ type: "forget" });
    else closed = true;
    return update();
  }
  if (what === "locked") return void attempt(() => ask({ type: "open" }));
  if (what === "offer") return void attempt(save);
  const [near] = view.near;
  if (what === "near") {
    if (near?.kinship === "related") void attempt(() => ask({ type: "use_here", login: near.login.id }));
    return;
  }
  const login = click.type === "row" ? logins().find(({ id }) => id === click.id) : logins()[0];
  if (what && login) void attempt(() => what === "key" ? addKey(login) : what === "code" ? fillCode(login) : fillLogin(login));
}

/** Does one thing at a time, and says what went wrong. */
async function attempt(what: () => Promise<PageReply | void>) {
  if (busy) return;
  busy = true;
  update();
  const reply = await what();
  busy = false;
  if (reply?.type === "failed") say({ title: "That didn't work", text: reply.message, sign: "warn" });
  else update();
}

const HIDDEN: PageReply = { type: "failed", message: "The field is hidden or gone." };

function done(title: string, login: Login, before: Step[], extra?: string) {
  say({ title, text: login.title, act: { name: "Undo", lit: false }, extra, sign: "ok" }, async (click) => {
    if (click.type === "act") {
      undo(before);
      // It may be filled again after a click into the field.
      silence();
    } else if (click.type === "extra") {
      const reply = await ask({ type: "copy", login: login.id });
      if (reply.type === "copied") say({ title: "Code copied", text: reply.clears_in ? `Clears in ${reply.clears_in} seconds` : login.title, sign: "ok" });
      else if (reply.type === "failed") say({ title: "That didn't work", text: reply.message, sign: "warn" });
    }
  });
}

async function fillLogin(login: Login, made = false): Promise<PageReply | void> {
  const target = found;
  const secrets = (made ? [target?.fresh ?? target?.password, target?.again] : [target?.password]).filter((field) => !!field);
  const reply = await ask({ type: "login", login: login.id });
  if (reply.type !== "login") return reply;
  if (!target || target !== found && fields().every((field) => field !== target.username && !secrets.includes(field))) return HIDDEN;
  const steps: Step[] = [];
  if (target.username && reply.username) steps.push({ field: target.username, value: reply.username });
  const { password } = reply;
  if (password) steps.push(...secrets.map((field) => ({ field, value: password })));
  for (const { field, value } of steps) filled.set(field, value);
  const before = fill(steps);
  if (!before) return HIDDEN;
  for (const field of [target.username, ...secrets]) if (field) finished.add(field);
  typing = null;
  done(`Filled as ${who(login)}`, login, before, login.has_code && !found?.code.length ? "Copy code" : undefined);
}

async function fillCode(login: Login): Promise<PageReply | void> {
  // A code that ends in a moment would be refused.
  const first = await ask({ type: "code", login: login.id, fill: false });
  if (first.type !== "code") return first;
  const left = first.ends - now();
  if (left < WORTH) await new Promise((resolve) => setTimeout(resolve, left * 1000 + 50));
  const reply = await ask({ type: "code", login: login.id, fill: true });
  if (reply.type !== "code") return reply;
  const target = found?.code ?? [];
  if (!target[0]) return HIDDEN;
  const steps = target.length > 1
    ? target.slice(0, reply.code.length).map((field, i) => ({ field, value: reply.code[i]! }))
    : [{ field: target[0], value: reply.code }];
  const before = fill(steps);
  if (!before) return HIDDEN;
  for (const field of target) finished.add(field);
  done("Code filled", login, before);
}

async function save(): Promise<PageReply | void> {
  const { offer } = view;
  const reply = await ask({ type: "save" });
  if (reply.type !== "done") return reply;
  say({ title: offer?.update ? "Updated" : "Saved in your vault", text: offer?.username || offer?.title || "", sign: "ok" });
}

/** For "Find fields" in the popup. */
function scanForUser() {
  finished = new WeakSet();
  closed = false;
  wanted = true;
  note = null;
  key = false;
  for (const picture of squares(roots(document, bar.host))) pictures.delete(picture);
  scan();
  send({ type: "refresh" });
  const marks = fields();
  marks.forEach(glow);
  if (view.state !== "open") return;
  const names = [found?.username && "username", found?.password && "password", found?.fresh && "new password", found?.code.length && "code"].filter(Boolean);
  const text = names.join(", ");
  const title = !marks.length ? "No login fields here" : names.length === 1 ? "1 field found" : `${names.length} fields found`;
  const right = { title, text: text ? text[0]!.toUpperCase() + text.slice(1) : "Point at them yourself", act: { name: text ? "Right" : "Choose", lit: true }, extra: text ? "Choose" : undefined };
  say(right, (click) => {
    silence();
    if (!text || click.type === "extra") {
      picking = { want: "username", places: { username: null, password: null, code: null } };
      for (const field of visibleInputs(roots(document, bar.host))) glow(field);
      return update();
    }
    const page = roots(document, bar.host);
    const place = (field?: HTMLInputElement) => field ? placeOf(page, field) : null;
    // Six boxes are found again by themselves, and so is a form for a new account.
    if (found && !found.fresh && found.code.length < 2) {
      const places = { username: place(found.username), password: place(found.password), code: place(found.code[0]) };
      void attempt(() => remember(places));
    }
  }, 10_000);
}

const glow = (field: HTMLInputElement) => field.animate(
  [{ outline: "3px solid #b48cff", outlineOffset: "3px" }, { outline: "3px solid transparent", outlineOffset: "3px" }],
  { duration: 1800, easing: "ease-in" },
);

async function remember(places: Places | null): Promise<PageReply | void> {
  const reply = await ask({ type: "remember", places });
  if (reply.type !== "done") return reply;
  say({ title: places ? "Remembered" : "Forgotten", text: places ? `For ${location.host}` : "Yaksha looks for the fields itself", sign: "ok" }, undefined, 2200);
}

function pick(event: Event) {
  const target = event.composedPath()[0] as HTMLInputElement;
  const page = roots(document, bar.host);
  if (event.type !== "pointerdown" || !visibleInputs(page).includes(target)) return;
  glow(target);
  picked(placeOf(page, target));
}

/** Goes on with the next field. A page rarely has one for a code beside the password. */
function picked(place: string | null) {
  if (!picking) return;
  const { want, places } = picking;
  places[want] = place;
  if (want === "username") picking = { want: "password", places };
  else if (want === "password" && !place) picking = { want: "code", places };
  else {
    picking = null;
    void attempt(() => remember(places.username || places.password || places.code ? places : null));
  }
  update();
}

function stopPicking() {
  picking = null;
  update();
}

/** The app has saved a new login for this page. The user pressed "Save and fill" there. */
function fillMade(id: string) {
  scan();
  const login = view.logins.find((login) => login.id === id);
  if (!login) return;
  if (found?.password || found?.fresh) void attempt(() => fillLogin(login, true));
  else say({ title: "Saved in your vault", text: "There is no password field here", sign: "ok" });
}

/** Has the app look for a key in a picture, once it is in view. */
async function readKey(found: Element[]) {
  if (key || closed || view.state !== "open" || !view.logins.length || document.visibilityState !== "visible") return;
  const picture = found.find((picture) => (pictures.get(picture) ?? 0) < 3);
  if (!picture || !port) return;
  const { left, top, width, height } = picture.getBoundingClientRect();
  const over = bar.host.getBoundingClientRect();
  // The bar would be in the picture.
  if (bar.shown && left < over.right && left + width > over.left && top < over.bottom + 20) return;
  pictures.set(picture, (pictures.get(picture) ?? 0) + 1);
  const reply = await ask({ type: "read_key", part: { left, top, width, height }, across: innerWidth });
  if (reply.type === "done") {
    key = true;
    update();
  } else later();
}

async function addKey(login: Login): Promise<PageReply | void> {
  const reply = await ask({ type: "add_key", login: login.id });
  key = false;
  if (reply.type !== "done") return reply;
  say({ title: "Codes added", text: login.title, sign: "ok" }, undefined, 2200);
}

// Starting and stopping

function begin() {
  if (!document.documentElement || self.origin === "null") return;
  connect();
  scan();
  document.addEventListener("visibilitychange", () => {
    if (document.visibilityState === "visible") send({ type: "refresh" });
  });
  // The browser cuts the connection of pages that it keeps to go back to.
  addEventListener("pageshow", (event) => event.persisted && connect());
  addEventListener("scroll", () => later(), { passive: true });
}

/** The extension was updated or removed. This script can't do anything any more. */
function stop() {
  changes.disconnect();
  clearTimeout(timer);
  clearTimeout(ticking);
  clearTimeout(noteTimer);
  bar.hide();
}

if ("prerendering" in document && document.prerendering) document.addEventListener("prerenderingchange", begin, { once: true });
else begin();
