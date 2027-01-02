// Sits between the app, the pages and the popup. Everything that it knows about a tab is only in memory.
import { App, Refused } from "./app";
import type { Login } from "./bindings/Login";
import type { Near } from "./bindings/Near";
import type { Places } from "./bindings/Places";
import { icon, type Mood } from "./guardian";
import { pointsOf } from "./picture";
import { type FromPage, type FromPopup, type Offer, type PageAsk, type PageReply, type PageView, type PopupView, type Seen, type ToPage, type ToPopup } from "./wire";

/** Seconds that a typed login is kept. */
const TYPED_LASTS = 120;
const LONGEST = 4096;
const FONTS = ["head", "text", "bold", "secret"];

interface Typed {
  page: chrome.runtime.Port;
  url: string;
  username: string;
  password: string;
  signup: boolean;
  timer: ReturnType<typeof setTimeout>;
}

interface Tab {
  page?: chrome.runtime.Port;
  /** Only scheme, host and port. */
  url: string;
  seen?: Seen;
  logins: Login[];
  near?: Near[];
  places?: Places | null;
  /** The user wants a new login for this page. */
  making?: boolean;
  /** The login that was filled last, for pages that ask for the password or a code later. */
  chosen?: string;
  /** A username that was typed on a page without a password. */
  name?: { url: string; username: string };
  typed?: Typed;
  offer?: Offer & { login: string | null };
}

const tabs = new Map<number, Tab>();
const popups = new Set<chrome.runtime.Port>();
let digits: string | null = null;
let message: string | null = null;

const app = new App({
  changed,
  decided(allowed) {
    digits = null;
    message = allowed ? null : "Yaksha said no. You can try again in half a minute.";
  },
  moved() {
    for (const [id, tab] of tabs) void refresh(id, tab);
  },
  async made(url, login) {
    for (const [id, tab] of tabs) {
      if (!tab.making || tab.url !== url) continue;
      tab.making = false;
      await refresh(id, tab);
      send(tab, { type: "made", login });
    }
  },
});

const usable = () => app.running && app.state.allowed;
const open = () => usable() && app.state.open;

// The icon

let drawn = "";
function drawIcon() {
  const mood: Mood = open() ? "open" : usable() ? "locked" : "off";
  const now = JSON.stringify([mood, app.look?.accent, app.look?.logo]);
  if (now === drawn) return;
  drawn = now;
  const imageData = Object.fromEntries([16, 24, 32, 48].map((size) => [size, icon(size, mood, app.look)]));
  void chrome.action.setIcon({ imageData });
  void chrome.action.setBadgeBackgroundColor({ color: "#1a2233" });
  void chrome.action.setBadgeTextColor?.({ color: "#ffffff" });
}

function count(id: number, tab: Tab) {
  const text = tab.logins.length ? String(tab.logins.length) : "";
  // The tab may be gone by now.
  chrome.action.setBadgeText({ tabId: id, text }).catch(() => {});
}

// Pages

function send(tab: Tab, message: ToPage) {
  try {
    tab.page?.postMessage(message);
  } catch {
    // It is being closed.
  }
}

function show(id: number, tab: Tab) {
  count(id, tab);
  const { chosen, offer } = tab;
  const logins = tab.logins.toSorted((a, b) => Number(b.id === chosen) - Number(a.id === chosen));
  const view: PageView = {
    state: open() ? "open" : usable() ? "locked" : "off",
    look: app.look,
    logins,
    near: tab.near ?? [],
    places: tab.places ?? null,
    offer: offer ? { title: offer.title, username: offer.username, site: offer.site, update: offer.update } : null,
  };
  send(tab, { type: "view", view });
}

/** Asks which logins fit this tab now. */
async function refresh(id: number, tab: Tab) {
  const { page, url } = tab;
  let logins: Login[] = [];
  let near: Near[] = [];
  let places: Places | null = null;
  if (open() && page) {
    try {
      const reply = await app.ask({ type: "logins", url });
      if (reply.type === "logins") ({ logins, near, places } = reply);
    } catch {
      // Locked in the meantime. The app says so itself.
    }
  }
  if (tab.page !== page) return;
  Object.assign(tab, open() ? { logins, near, places } : { logins: [], near: [], places: null });
  show(id, tab);
  await consider(id, tab);
}

let was = "";
function changed() {
  drawIcon();
  for (const popup of popups) popup.postMessage({ type: "view", view: popupView() } satisfies ToPopup);
  const is = JSON.stringify([usable(), open(), app.look]);
  if (is === was) return;
  was = is;
  for (const [id, tab] of tabs) {
    if (!open()) Object.assign(tab, { logins: [], near: [], places: null });
    void refresh(id, tab);
  }
}

function forget(tab: Tab) {
  clearTimeout(tab.typed?.timer);
  delete tab.typed;
  delete tab.offer;
}

function keep(id: number, tab: Tab, page: chrome.runtime.Port, { username, password, signup }: { username: string; password: string; signup: boolean }) {
  if (typeof username !== "string" || typeof password !== "string" || username.length > LONGEST || password.length > LONGEST) return;
  if (!password) {
    tab.name = { url: tab.url, username };
    return;
  }
  if (!username && tab.name?.url === tab.url) username = tab.name.username;
  forget(tab);
  const timer = setTimeout(() => {
    forget(tab);
    show(id, tab);
  }, TYPED_LASTS * 1000);
  tab.typed = { page, url: tab.url, username, password, signup: !!signup, timer };
}

/** Offers to save what was typed, once the website seems to have taken it. */
async function consider(id: number, tab: Tab) {
  const { typed, seen, page } = tab;
  if (!typed || !seen || !open()) return;
  const again = typed.page === page ? seen.password : seen.login === "login" && seen.password && !typed.signup;
  if (again) {
    if (tab.offer) {
      delete tab.offer;
      show(id, tab);
    }
    return;
  }
  if (tab.offer) return;
  const { url, username, password } = typed;
  const site = new URL(url).host;
  try {
    const reply = await app.ask({ type: "check", url, username, password, login: tab.chosen ?? null });
    if (tab.typed !== typed) return;
    if (reply.type === "known") forget(tab);
    else if (reply.type === "changed") tab.offer = { title: reply.login.title, username: reply.login.username, site, update: true, login: reply.login.id };
    else if (reply.type === "new") tab.offer = { title: site, username, site, update: false, login: null };
    show(id, tab);
  } catch (error) {
    // While the vault is locked, it waits for its two minutes.
    if (!(error instanceof Refused && error.code === "locked")) forget(tab);
  }
}

async function fonts(): Promise<string[]> {
  return Promise.all(FONTS.map(async (name) => {
    const bytes = new Uint8Array(await (await fetch(chrome.runtime.getURL(`${name}.woff2`))).arrayBuffer());
    let text = "";
    for (const byte of bytes) text += String.fromCharCode(byte);
    return btoa(text);
  }));
}

async function answer(id: number, tab: Tab, ask: PageAsk): Promise<PageReply> {
  const { url } = tab;
  switch (ask.type) {
    case "login": {
      const reply = await app.ask({ type: "login", url, login: ask.login });
      if (reply.type !== "login") break;
      tab.chosen = ask.login;
      // A page that asks only for the username gets only that.
      return { type: "login", username: reply.username, password: tab.seen?.password ? reply.password : null };
    }
    case "code": {
      const reply = await app.ask({ type: "code", url, login: ask.login, fill: ask.fill });
      if (reply.type !== "code") break;
      if (ask.fill) tab.chosen = ask.login;
      return reply;
    }
    case "copy": {
      const reply = await app.ask({ type: "copy_code", url, login: ask.login });
      if (reply.type !== "copied") break;
      return reply;
    }
    case "save": {
      const { typed, offer } = tab;
      if (!typed || !offer) throw new Refused("not_found", "That took too long. Sign in again to save it.");
      const { url, username, password } = typed;
      await app.ask({ type: "save", url, username, password, login: offer.login });
      forget(tab);
      await refresh(id, tab);
      return { type: "done" };
    }
    case "remember":
      await app.ask({ type: "remember", url, places: ask.places });
      await refresh(id, tab);
      return { type: "done" };
    case "generate":
      // Only the page that asked last gets the new login.
      for (const other of tabs.values()) other.making = other === tab;
      await app.ask({ type: "generate", url, username: ask.username.slice(0, LONGEST / 4) });
      return { type: "done" };
    case "use_here":
      await app.ask({ type: "use_here", url, login: ask.login });
      return { type: "done" };
    case "read_key": {
      const { active, windowId } = await chrome.tabs.get(id);
      if (!active) break;
      const picture = await chrome.tabs.captureVisibleTab(windowId, { format: "png" });
      // The user may have gone to another tab, which is nobody's business here.
      const [now] = await chrome.tabs.query({ active: true, windowId });
      if (now?.id !== id || !tab.page) break;
      await app.ask({ type: "read_key", url, ...await pointsOf(picture, ask.part, ask.across) });
      return { type: "done" };
    }
    case "add_key":
      await app.ask({ type: "add_key", url, login: ask.login });
      await refresh(id, tab);
      return { type: "done" };
    case "forget":
      forget(tab);
      show(id, tab);
      return { type: "done" };
    case "open":
      await app.ask({ type: "open" });
      return { type: "done" };
    case "fonts":
      return { type: "fonts", fonts: await fonts() };
  }
  throw new Refused("failed", "Yaksha gave another answer.");
}

function pageConnected(page: chrome.runtime.Port) {
  const { sender } = page;
  const id = sender?.tab?.id;
  // The browser says where the page is. What the page says about itself doesn't count.
  if (id === undefined || sender?.frameId !== 0 || !sender.url || sender.origin === "null") return page.disconnect();
  const tab = tabs.get(id) ?? { url: "", logins: [] };
  tabs.set(id, tab);
  // The app needs no more than this, and addresses can be long and private.
  Object.assign(tab, { page, url: new URL(sender.url).origin, seen: undefined, logins: [], near: [], places: null, making: false });
  page.onMessage.addListener(async (message: FromPage) => {
    if (tab.page !== page) return;
    switch (message.type) {
      case "seen":
        tab.seen = message.seen;
        return consider(id, tab);
      case "refresh":
        return refresh(id, tab);
      case "typed":
        keep(id, tab, page, message);
        return;
      case "ask": {
        const reply = await answer(id, tab, message.ask).catch((error: unknown): PageReply => (
          { type: "failed", message: error instanceof Refused ? error.message : "Something went wrong." }
        ));
        // The tab may show another page by now.
        if (tab.page === page) send(tab, { type: "reply", id: message.id, reply });
      }
    }
  });
  page.onDisconnect.addListener(() => {
    void chrome.runtime.lastError;
    if (tab.page === page) delete tab.page;
  });
  void refresh(id, tab);
}

// The popup

function popupView(): PopupView {
  const { state } = app;
  const where = () => {
    if (!app.reachable) return "missing";
    if (!app.running) return "off";
    if (!state.allowed) return digits ? "waiting" : "new";
    return state.open ? "open" : "locked";
  };
  return { state: where(), look: app.look, vault: state.vault, locks_at: state.locks_at, time: app.time, digits, message };
}

/** The name to show in the app. It is only what this browser says about itself. */
function browserName(): string {
  const agent = navigator as Navigator & { userAgentData?: { brands: { brand: string }[] } };
  const brands = agent.userAgentData?.brands.map(({ brand }) => brand) ?? [];
  const known = ["Brave", "Microsoft Edge", "Vivaldi", "Opera", "Google Chrome", "Chromium"].find((name) => brands.includes(name));
  return known ?? (navigator.userAgent.includes("Firefox") ? "Firefox" : "Browser");
}

function popupConnected(popup: chrome.runtime.Port) {
  // Only the extension's own pages, which are not in a tab's page.
  if (popup.sender?.url !== chrome.runtime.getURL("popup.html")) return popup.disconnect();
  popups.add(popup);
  popup.onDisconnect.addListener(() => popups.delete(popup));
  popup.onMessage.addListener(async (ask: FromPopup) => {
    message = null;
    try {
      if (ask.type === "generate" && !tabs.get(ask.tab)?.page) {
        // Without a website there is still the generator itself.
        await app.ask({ type: "generate", url: null, username: "" });
        popup.postMessage({ type: "scanned", done: true } satisfies ToPopup);
        return;
      }
      if (ask.type === "scan" || ask.type === "generate") {
        const tab = tabs.get(ask.tab);
        if (tab?.page) send(tab, { type: ask.type });
        popup.postMessage({ type: "scanned", done: !!tab?.page } satisfies ToPopup);
        return;
      }
      if (ask.type === "connect") {
        const reply = await app.ask({ type: "connect", name: browserName() });
        digits = reply.type === "compare" ? reply.code : null;
      } else await app.ask({ type: ask.type });
    } catch (error) {
      message = error instanceof Refused ? error.message : "Something went wrong.";
    }
    changed();
  });
  popup.postMessage({ type: "view", view: popupView() } satisfies ToPopup);
  void app.connect();
}

// Starting

chrome.runtime.onConnect.addListener((port) => {
  if (port.name === "page") pageConnected(port);
  else if (port.name === "popup") popupConnected(port);
});
// Without a listener the browser would not start this script before it opens a website.
chrome.runtime.onStartup.addListener(() => {});
chrome.tabs.onRemoved.addListener((id) => {
  const tab = tabs.get(id);
  if (tab) forget(tab);
  tabs.delete(id);
});
chrome.commands.onCommand.addListener((_, tab) => {
  const found = tab?.id === undefined ? undefined : tabs.get(tab.id);
  if (found) send(found, { type: "focus" });
});
// While the bridge isn't there, it may come: the user turns the browser on in Yaksha.
chrome.alarms.onAlarm.addListener(() => void app.connect());
void chrome.alarms.create("connect", { periodInMinutes: 1 });
// Scripts in pages have no business with the key. Older Firefox can't say so.
void chrome.storage.local.setAccessLevel?.({ accessLevel: "TRUSTED_CONTEXTS" });
void app.connect();
