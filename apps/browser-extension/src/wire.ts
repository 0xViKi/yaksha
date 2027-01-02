// What the parts of the extension say to each other. The page's part is the one that a website could take over, so the
// background checks what it says and never gives it the key.
import type { Login } from "./bindings/Login";
import type { Look } from "./bindings/Look";
import type { Near } from "./bindings/Near";
import type { Places } from "./bindings/Places";

/** What can be filled on a page. */
export interface Seen {
  /** `signup` has a field for a new password only. */
  login: "none" | "login" | "signup";
  password: boolean;
  code: boolean;
}

export interface Offer {
  title: string;
  username: string;
  /** Where it was typed. */
  site: string;
  /** The password of a login that is there already. */
  update: boolean;
}

/** What the bar needs to know. */
export interface PageView {
  state: "off" | "locked" | "open";
  look: Look | null;
  /** The likeliest first. */
  logins: Login[];
  /** Logins of addresses that are nearly this one, if none fits. */
  near: Near[];
  /** Which fields the user chose here. */
  places: Places | null;
  offer: Offer | null;
}

export type FromPage =
  | { type: "seen"; seen: Seen }
  /** The user came back to this page or clicked into a field: are there new logins? */
  | { type: "refresh" }
  | { type: "typed"; username: string; password: string; signup: boolean }
  | { type: "ask"; id: number; ask: PageAsk };

export type PageAsk =
  | { type: "login"; login: string }
  | { type: "code"; login: string; fill: boolean }
  | { type: "copy"; login: string }
  | { type: "save" }
  | { type: "remember"; places: Places | null }
  | { type: "generate"; username: string }
  | { type: "use_here"; login: string }
  /** Looks for a key in this part of the window. */
  | { type: "read_key"; part: Part; across: number }
  | { type: "add_key"; login: string }
  | { type: "forget" }
  | { type: "open" }
  | { type: "fonts" };

/** In the units of the page. */
export interface Part {
  left: number;
  top: number;
  width: number;
  height: number;
}

export type PageReply =
  | { type: "login"; username: string; password: string | null }
  | { type: "code"; code: string; ends: number; period: number }
  | { type: "copied"; clears_in: number | null }
  | { type: "fonts"; fonts: string[] }
  | { type: "done" }
  | { type: "failed"; message: string };

export type ToPage =
  | { type: "view"; view: PageView }
  | { type: "reply"; id: number; reply: PageReply }
  /** Move to the bar. */
  | { type: "focus" }
  /** Look again, and show what is there. */
  | { type: "scan" }
  /** The user wants a new password here. */
  | { type: "generate" }
  /** They made one in the app. */
  | { type: "made"; login: string };

export interface PopupView {
  state: "missing" | "off" | "new" | "waiting" | "locked" | "open";
  look: Look | null;
  vault: string | null;
  locks_at: number | null;
  /** How many seconds there were when the app last said so. */
  time: number | null;
  /** The digits to compare. */
  digits: string | null;
  message: string | null;
}

export type FromPopup = { type: "lock" } | { type: "open" } | { type: "connect" } | { type: "scan" | "generate"; tab: number };
export type ToPopup = { type: "view"; view: PopupView } | { type: "scanned"; done: boolean };

/** Seconds since 1970. */
export const now = () => Date.now() / 1000;
