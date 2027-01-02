// The popup behind the toolbar icon: the lock with a ring that runs down until the vault locks, a heartbeat, and another look for fields. It never shows a login.
import { dress, eyes, svg } from "./guardian";
import { type FromPopup, now, type PopupView, type ToPopup } from "./wire";

const BEATS = {
  open: "M0 17H30L34 17 37 12 40 17H45L48 21 53 3 58 31 62 17H70L75 11 80 17H120",
  locked: "M0 17H52L55 14 58 20 61 17H120",
  off: "M0 17H120",
};
const ICONS = {
  dice: "M5 4h14a1 1 0 0 1 1 1v14a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V5a1 1 0 0 1 1-1zM8.5 8.5v.01M15.5 8.5v.01M12 12v.01M8.5 15.5v.01M15.5 15.5v.01",
  scan: "M4 8V4h4M16 4h4v4M20 16v4h-4M8 20H4v-4M4 12h16",
};
/** What the lock control says, and what it does. */
const WORDS: Record<PopupView["state"], { name: string; hover: string; ask: FromPopup["type"] | null }> = {
  missing: { name: "Not connected", hover: "Not connected", ask: null },
  off: { name: "App closed", hover: "Start it", ask: "open" },
  new: { name: "New browser", hover: "Connect", ask: "connect" },
  waiting: { name: "Compare", hover: "Open Yaksha", ask: "open" },
  locked: { name: "Locked", hover: "Unlock", ask: "open" },
  open: { name: "Unlocked", hover: "Lock now", ask: "lock" },
};

const strip = document.querySelector("main")!;
const background = chrome.runtime.connect({ name: "popup" });
let view: PopupView | null = null;
let advice = "";
let drawn = "";

const send = (message: FromPopup) => background.postMessage(message);
/** Runs from the first accent to the second. */
const blend = (id: string, line: Record<string, string>) => svg("linearGradient", { id, ...line }, svg("stop", { offset: "0", class: "from" }), svg("stop", { offset: "1", class: "to" }));
const picture = (d: string, box = "0 0 24 24", more = {}) => svg("svg", { viewBox: box, "aria-hidden": "true", ...more }, svg("path", { d }));

function make(tag: string, attributes: Record<string, string> = {}, ...children: (Node | string)[]) {
  const element = document.createElement(tag);
  for (const [key, value] of Object.entries(attributes)) element.setAttribute(key, value);
  element.append(...children);
  return element;
}

const circle = (name: string) => svg("circle", { class: name, cx: "29", cy: "29", r: "26", pathLength: "100" });

function timeLeft() {
  const left = Math.max(0, Math.ceil((view?.locks_at ?? 0) - now()));
  return `${Math.floor(left / 60)}:${String(left % 60).padStart(2, "0")}`;
}

function below({ state }: PopupView): string {
  const vault = view?.vault ?? "Your vault";
  switch (state) {
    case "missing": return "Yaksha not found";
    case "off": return "Start Yaksha";
    case "new": return "Connect it first";
    case "waiting": return "Waiting for you";
    case "locked": return vault;
    case "open": return view?.locks_at ? `${timeLeft()} ${vault}` : vault;
  }
}

function explanation({ state, digits, message }: PopupView): HTMLElement[] {
  const lines: HTMLElement[] = [];
  if (state === "missing") lines.push(make("p", {}, "Open Yaksha, go to Settings, then Browsers, and turn this browser on. It connects within a minute."));
  if (state === "new" && !message) lines.push(make("p", {}, "Yaksha doesn't know this browser yet. Press Connect, then allow it in the app."));
  if (state === "waiting") lines.push(make("p", {}, "Does Yaksha show the same digits? Then allow this browser there.", make("strong", { class: "digits" }, `${digits?.slice(0, 2)} ${digits?.slice(2)}`)));
  if (message) lines.push(make("p", { role: "alert" }, message));
  if (advice) lines.push(make("p", { role: "alert" }, advice));
  return lines;
}

function draw() {
  if (!view) return;
  dress(document.documentElement, view.look);
  const { state } = view;
  const words = WORDS[state];
  const grey = state === "missing" || state === "off";
  const shape = JSON.stringify([state, view.digits, view.message, advice, view.vault]);
  if (shape !== drawn) {
    drawn = shape;
    const mood = state === "open" ? "open" : grey ? "off" : "locked";
    const beat = svg("svg", { class: `beat ${mood === "locked" ? "calm" : ""}`, viewBox: "0 0 120 34", preserveAspectRatio: "none", "aria-hidden": "true" },
      blend("along", { gradientUnits: "userSpaceOnUse", x1: "0", y1: "0", x2: "120", y2: "0" }),
      svg("path", { class: "line", d: BEATS[mood] }), ...mood === "off" ? [] : [svg("path", { class: "pulse", d: BEATS[mood] })]);
    const control = make("button", { class: `control ${state === "open" ? "" : "shut"}` },
      make("span", { class: "ring" }, svg("svg", { viewBox: "0 0 58 58", "aria-hidden": "true" }, blend("around", { x1: "1", y1: "0", x2: "0", y2: "1" }),
        circle("base"), ...state === "open" ? [circle("time")] : []), eyes()),
      make("span", { class: "words" },
        make("b", { class: "rest" }, words.name), make("b", { class: "hover" }, words.hover),
        beat, make("small", { class: "below" })));
    control.onclick = () => words.ask && send({ type: words.ask } as FromPopup);
    const tool = (type: "scan" | "generate", name: string, label: string, icon: string) => {
      const button = make("button", { class: "tool", title: name, "aria-label": label }, picture(icon)) as HTMLButtonElement;
      button.disabled = state !== "open";
      button.onclick = async () => {
        const [tab] = await chrome.tabs.query({ active: true, currentWindow: true });
        if (tab?.id !== undefined) send({ type, tab: tab.id });
      };
      return button;
    };
    const tools = [tool("scan", "Find fields", "Find fields again", ICONS.scan), tool("generate", "Generator", "Password generator", ICONS.dice)];
    const lines = explanation(view);
    strip.className = grey ? "grey" : "";
    strip.replaceChildren(make("div", { class: "row" }, control, ...tools), ...lines.length ? [make("div", { class: "more" }, ...lines)] : []);
  }
  strip.querySelector(".below")!.textContent = below(view);
  const left = view.locks_at && view.time ? Math.min(1, Math.max(0, (view.locks_at - now()) / view.time)) : 1;
  strip.querySelector(".time")?.setAttribute("stroke-dasharray", `${left * 100} 101`);
}

background.onMessage.addListener((message: ToPopup) => {
  if (message.type === "view") ({ view } = message);
  else if (message.done) return window.close();
  else advice = "Yaksha can't see this page. Reload it, or open a website.";
  draw();
});
setInterval(draw, 1000);
