// The connection to the app, through the program that the browser starts for it.
import type { Answer } from "./bindings/Answer";
import type { Ask } from "./bindings/Ask";
import type { Event } from "./bindings/Event";
import type { Look } from "./bindings/Look";
import type { Problem } from "./bindings/Problem";
import type { Reply } from "./bindings/Reply";
import type { State } from "./bindings/State";
import { now } from "./wire";

const HOST = "io.github.0xviki.yaksha";
const PATIENCE = 10_000;
const NOBODY: State = { allowed: false, open: false, vault: null, locks_at: null, look: null };

export class Refused extends Error {
  constructor(readonly code: Problem["code"], message: string) {
    super(message);
  }
}

export class App {
  /** Whether the browser can start the bridge at all. */
  reachable = false;
  running = false;
  state = NOBODY;
  /** Seconds until the vault locks, counted from the last time that something was done in it. */
  time: number | null = null;
  look: Look | null = null;
  #port: chrome.runtime.Port | null = null;
  #next = 1;
  #waiting = new Map<number, (answer: Reply | Refused) => void>();

  constructor(readonly tell: {
    /** Something is different. */
    changed: () => void;
    /** The user allowed this browser, or did not. */
    decided: (allowed: boolean) => void;
    /** Pages may have other logins now. */
    moved: () => void;
    /** The user made a login for this address. */
    made: (url: string, login: string) => void;
  }) {}

  /** Starts the bridge, unless it runs. */
  async connect() {
    if (this.#port) return;
    const port = chrome.runtime.connectNative(HOST);
    this.#port = port;
    port.onMessage.addListener((message: Answer | Event) => void this.#hear(message));
    port.onDisconnect.addListener(() => {
      // Reading it tells the browser that this is expected.
      void chrome.runtime.lastError;
      if (this.#port !== port) return;
      this.#port = null;
      this.reachable = false;
      this.#gone();
      this.tell.changed();
    });
    this.look ??= (await chrome.storage.local.get<{ look?: Look }>("look")).look ?? null;
    this.tell.changed();
  }

  ask(ask: Ask): Promise<Reply> {
    return new Promise((resolve, reject) => {
      const port = this.#port;
      if (!port) return reject(new Refused("off", "Yaksha isn't connected."));
      const id = this.#next++;
      const timer = setTimeout(() => answer(new Refused("failed", "Yaksha didn't answer.")), PATIENCE);
      const answer = (answer: Reply | Refused) => {
        clearTimeout(timer);
        this.#waiting.delete(id);
        if (answer instanceof Refused) reject(answer);
        else resolve(answer);
      };
      this.#waiting.set(id, answer);
      port.postMessage({ id, ask });
    });
  }

  async #hear(message: Answer | Event) {
    if ("reply" in message) return this.#waiting.get(message.reply.id)?.(message.reply.reply);
    if ("error" in message) {
      const { code, message: text } = message.error.error;
      return this.#waiting.get(message.error.id)?.(new Refused(code, text));
    }
    switch (message.event) {
      case "app":
        this.reachable = true;
        this.running = message.running;
        if (message.running) {
          const { key } = await chrome.storage.local.get<{ key?: string }>("key");
          this.ask({ type: "hello", key: key ?? null }).catch(() => {});
        } else this.#gone();
        break;
      case "state": {
        const { event: _, ...state } = message;
        if (!state.locks_at) this.time = null;
        else if (!this.time || state.locks_at > (this.state.locks_at ?? 0)) this.time = state.locks_at - now();
        this.state = state;
        if (state.look) {
          this.look = state.look;
          void chrome.storage.local.set({ look: state.look });
        }
        break;
      }
      case "allowed":
        await chrome.storage.local.set({ key: message.key });
        this.tell.decided(true);
        break;
      case "made":
        return this.tell.made(message.url, message.login);
      case "changed":
        return this.tell.moved();
      case "refused":
        this.tell.decided(false);
    }
    this.tell.changed();
  }

  #gone() {
    this.running = false;
    this.state = NOBODY;
    this.time = null;
    for (const answer of [...this.#waiting.values()]) answer(new Refused("off", "Yaksha isn't running."));
  }
}
