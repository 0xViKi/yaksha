// The bar on the page: the eyes, and a piece that opens and unfolds, in the browser's top layer, in a shadow root that the website can't open.
import theme from "../../desktop/src/theme.css";
import style from "./bar.css";
import type { Look } from "./bindings/Look";
import { dress, eyes, svg } from "./guardian";
import parts from "./parts.css";

/** Milliseconds that the bar has to be in view before a click counts. */
const SETTLES = 500;
/** Times in ten seconds that a website may push the bar away before the bar gives up. */
const PATIENCE = 20;

export interface Row {
  id: string;
  title: string;
  text: string;
}

/** What the bar shows. */
export interface Face {
  title: string;
  text: string;
  /** The big key on the right. */
  act?: { name: string; lit: boolean; busy?: boolean };
  extra?: string;
  shut?: boolean;
  /** The title is a code. */
  code?: boolean;
  /** How much of the time is left, from 0 to 1. */
  left?: number;
  rows?: Row[];
  /** Nothing to read: the bar stays small until the user points at it. */
  small?: boolean;
  sign?: "ok" | "warn";
}

export type Click = { type: "act" } | { type: "extra" } | { type: "close" } | { type: "row"; id: string };

// Shapes: outlines with round corners, drawn to the size of each piece.

type Corner = [x: number, y: number, radius: number];
function outline(corners: Corner[]): string {
  const toward = ([x, y, r]: Corner, [a, b]: Corner) => {
    const length = Math.hypot(a - x, b - y);
    const part = Math.min(r, length / 2) / length;
    return `${(x + (a - x) * part).toFixed(1)} ${(y + (b - y) * part).toFixed(1)}`;
  };
  const n = corners.length;
  return `${corners.map((corner, i) => {
    const [x, y] = corner;
    return `${i ? "L" : "M"}${toward(corner, corners[(i + n - 1) % n]!)}Q${x.toFixed(1)} ${y.toFixed(1)} ${toward(corner, corners[(i + 1) % n]!)}`;
  }).join("")}Z`;
}
/** How far the slanted edges lean, and the height of the bar that they belong to. */
const LEAN = 17;
const ROW = 52;
const SHAPES = {
  guard: (w: number, h: number) => outline([[0, 0, 11], [w, 0, 4], [w - LEAN, h, 4], [0, h, 11]]),
  // Below its first row it is as wide as it can be.
  hull: (w: number, h: number) => outline([[LEAN, 0, 5], [w - 13, 0, 3], [w, 13, 3], [w, h, 11], ...(h > ROW + 12 ? [[0, h, 11], [0, ROW, 5]] : [[0, h, 5]]) as Corner[]]),
  act: (w: number, h: number) => outline([[h * 0.34, 0, 5], [w - 9, 0, 3], [w, 9, 3], [w, h, 7], [0, h, 5]]),
};
const SIGNS = { ok: "m5 12.5 4.5 4.5L19 7.5", warn: "M12 3.5 2.5 20h19zM12 10v4M12 17v.01" };
type Shape = keyof typeof SHAPES;

function make(tag: string, attributes: Record<string, string> = {}, ...children: (Node | string)[]): HTMLElement {
  const element = document.createElement(tag);
  for (const [key, value] of Object.entries(attributes)) element.setAttribute(key, value);
  element.append(...children);
  return element;
}

function pane(shape: Shape, tag: string, attributes: Record<string, string>, ...children: Node[]) {
  const edge = svg("svg", { class: "edge", "aria-hidden": "true" }, svg("path", {}));
  return make(tag, { ...attributes, class: `pane ${shape} ${attributes.class ?? ""}`, "data-shape": shape },
    make("span", { class: "glass" }), edge, ...children);
}

const icon = (name: string, d: string) => svg("svg", { class: name, viewBox: "0 0 24 24", "aria-hidden": "true" }, svg("path", { d }));
const key = (name: string, does: string) => make("span", {}, make("kbd", {}, name), does);

function fit(panes: Iterable<HTMLElement>) {
  for (const pane of panes) {
    const { offsetWidth: w, offsetHeight: h } = pane;
    if (!w || !h) continue;
    const d = SHAPES[pane.dataset.shape as Shape](w, h);
    pane.querySelector<HTMLElement>(":scope > .glass")!.style.clipPath = `path("${d}")`;
    for (const path of pane.querySelectorAll(":scope > .edge path")) path.setAttribute("d", d);
  }
}

export class Bar {
  readonly host = make("div", { popover: "manual" });
  #root = this.host.attachShadow({ mode: "closed" });
  /** The widths of the host. */
  #widths = make("style");
  #bar = make("div", { class: "bar", role: "dialog", "aria-label": "Yaksha" });
  #defs: SVGElement;
  #shown = false;
  #place?: Element;
  #open = false;
  #face: Face | null = null;
  #drawn = "";
  /** Since when nothing was wrong with how the bar looks. */
  #since = Infinity;
  /** Other things in the top layer that are known to be below the bar. */
  #below = new Set<Element>();
  #fights: number[] = [];
  /** The website always pushes the bar away. It stays away then, and nothing is filled. */
  #lost = false;
  #clear = true;
  #watch?: IntersectionObserver;
  #sizes = new ResizeObserver(() => fit(this.#root.querySelectorAll<HTMLElement>(".pane")));

  constructor(readonly clicked: (click: Click) => void) {
    const sheet = make("style");
    sheet.textContent = theme.replaceAll(":root", ":host") + parts + style;
    const rim = svg("linearGradient", { id: "rim", x1: "0", y1: "0", x2: "1", y2: "1" },
      svg("stop", { offset: "0", class: "from" }), svg("stop", { offset: "0.45", class: "middle" }), svg("stop", { offset: "1", class: "to" }));
    this.#defs = svg("svg", { class: "defs", "aria-hidden": "true" }, rim);
    this.#root.append(sheet, this.#widths, this.#bar);
    this.#root.addEventListener("click", (event) => this.#click(event as MouseEvent));
    this.#root.addEventListener("keydown", (event) => this.#key(event as KeyboardEvent));
    // The website has no business with what happens in here.
    for (const name of ["pointerdown", "mousedown", "pointerup", "mouseup", "click", "dblclick", "keydown", "keyup", "keypress", "focusin", "focusout", "contextmenu"]) {
      this.#root.addEventListener(name, (event) => event.stopPropagation());
    }
    // Clicking the bar doesn't take the focus from the field.
    this.#root.addEventListener("pointerdown", (event) => event.preventDefault());
    this.#root.addEventListener("mousedown", (event) => event.preventDefault());
    this.host.addEventListener("toggle", () => {
      // The website closed it.
      if (this.#shown && !this.host.matches(":popover-open")) this.front();
    });
    document.addEventListener("toggle", (event) => {
      // Whatever opens goes on top, also something that was below before.
      if (event.isTrusted && this.#shown && event.target !== this.host && (event as ToggleEvent).newState === "open") this.front();
    }, true);
    for (const name of ["pointerover", "focusin"]) this.#root.addEventListener(name, (event) => this.#glide(event.target as Element));
    addEventListener("pointermove", (event) => this.#look(event), { passive: true });
  }

  get shown() {
    return this.#shown;
  }

  get focused() {
    return !!this.#root.activeElement;
  }

  show(face: Face, look: Look | null, place: Element) {
    if (this.#lost) return;
    dress(this.#bar, look);
    this.#face = face;
    this.#open &&= !!face.rows;
    if (!this.#shown || this.host.parentNode !== place || !this.host.isConnected) {
      this.#bar.classList.toggle("new", !this.#shown);
      this.#shown = true;
      // Moving it to the front later must not play this again.
      setTimeout(() => this.#bar.classList.remove("new"), SETTLES);
      this.#place = place;
      place.append(this.host);
      this.front();
      this.#watchOver();
    }
    this.#draw();
  }

  hide() {
    if (!this.#shown) return;
    this.#shown = false;
    this.#open = false;
    this.#drawn = "";
    this.#watch?.disconnect();
    this.#sizes.disconnect();
    this.host.remove();
    this.#bar.replaceChildren();
  }

  focus() {
    const button = this.#root.querySelector<HTMLElement>(".act") ?? this.#root.querySelector<HTMLElement>("button");
    button?.focus();
  }

  /** Puts the bar over everything else, and starts the wait for clicks again. */
  front() {
    if (!this.#shown || !this.host.isConnected) return;
    const now = performance.now();
    this.#fights = [...this.#fights.filter((time) => now - time < 10_000), now];
    if (this.#fights.length > PATIENCE) {
      this.#lost = true;
      return this.hide();
    }
    if (this.host.popover !== "manual") this.host.popover = "manual";
    const focus = this.#root.activeElement as HTMLElement | null;
    if (this.host.matches(":popover-open")) this.host.hidePopover();
    this.host.showPopover();
    focus?.focus();
    this.#below = this.#others();
    this.#since = performance.now();
  }

  /** The website took the bar out of the page. */
  return(place: Element) {
    if (!this.#shown || this.host.isConnected) return;
    this.#place = place;
    place.append(this.host);
    this.front();
  }

  /** Only Chromium can tell whether something that lets clicks through is above the bar. */
  #overlapped() {
    if ("isVisible" in IntersectionObserverEntry.prototype) return false;
    const bar = this.#bar.getBoundingClientRect();
    return [...this.#others()].some((other) => {
      if (other.contains(this.host)) return getComputedStyle(other).pointerEvents === "none";
      const { left, right, top, bottom } = other.getBoundingClientRect();
      return left < bar.right && right > bar.left && top < bar.bottom && bottom > bar.top;
    });
  }

  #others() {
    return new Set<Element>([...document.querySelectorAll(":popover-open, dialog:modal, :fullscreen")].filter((one) => one !== this.host));
  }

  #checkOrder() {
    if ([...this.#others()].every((one) => this.#below.has(one))) return true;
    this.front();
    return false;
  }

  #watchOver() {
    this.#watch?.disconnect();
    this.#clear = true;
    // Only Chromium knows `trackVisibility`. Others say nothing about it.
    const options = { threshold: [0, 0.9], trackVisibility: true, delay: 100 };
    this.#watch = new IntersectionObserver((entries) => {
      const clear = entries.at(-1)?.isVisible !== false;
      if (clear && !this.#clear) this.#since = performance.now();
      this.#clear = clear;
    }, options);
    this.#watch.observe(this.host);
  }

  /** Whether the user can see what they press. */
  #honest(button: HTMLElement, event: MouseEvent): boolean {
    if (!event.isTrusted || !this.#shown || !this.#checkOrder()) return false;
    if (this.host.parentNode !== this.#place) {
      // The website moved it.
      this.#place?.append(this.host);
      return false;
    }
    for (const part of [document.documentElement, this.host]) {
      const style = getComputedStyle(part);
      const plain = style.opacity === "1" && style.visibility === "visible" && style.mixBlendMode === "normal"
        && [style.filter, style.transform, style.translate, style.rotate, style.scale, style.clipPath, style.maskImage, style.perspective].every((value) => !value || value === "none");
      if (!plain) return false;
    }
    if (!this.host.matches(":popover-open") || !this.#clear || this.#overlapped() || performance.now() - this.#since < SETTLES) return false;
    const middle = this.#root.querySelector(".top") ?? button;
    return [button, middle].every((part) => {
      const { left, top, width, height } = part.getBoundingClientRect();
      const points = [[0.5, 0.5], [0.3, 0.3], [0.7, 0.7], [0.3, 0.7], [0.7, 0.3]] as const;
      return points.every(([x, y]) => document.elementFromPoint(left + width * x, top + height * y) === this.host);
    });
  }

  #click(event: MouseEvent) {
    const button = (event.target as Element).closest<HTMLElement>("[data-do]");
    if (!button) return;
    const { do: what, id } = button.dataset;
    if (what === "close") return this.clicked({ type: "close" });
    if (!this.#honest(button, event)) return this.front();
    if (what === "list") this.#unfold(!this.#open, event.detail === 0);
    else if (what === "row") {
      this.#open = false;
      this.clicked({ type: "row", id: id! });
    } else if (button.ariaDisabled !== "true") this.clicked({ type: what as "act" | "extra" });
  }

  #unfold(open: boolean, focus: boolean) {
    this.#open = open;
    // With the keyboard it is there at once: Enter doesn't count before the login can be seen.
    this.#bar.classList.toggle("quick", focus);
    this.#draw();
    if (focus) this.#root.querySelector<HTMLElement>(open ? ".login" : "[data-do=list]")?.focus();
  }

  #key(event: KeyboardEvent) {
    if (!event.isTrusted) return;
    if (event.key === "Escape") {
      event.preventDefault();
      if (this.#open) this.#unfold(false, true);
      else this.clicked({ type: "close" });
      return;
    }
    const step = { ArrowDown: 1, ArrowUp: -1 }[event.key];
    if (!step || !this.#face?.rows) return;
    event.preventDefault();
    if (!this.#open) return this.#unfold(true, true);
    const rows = [...this.#root.querySelectorAll<HTMLElement>(".login")];
    const at = rows.indexOf(this.#root.activeElement as HTMLElement);
    rows[(at + step + rows.length) % rows.length]?.focus();
  }

  /** The mark in the list follows the pointer and the keyboard. */
  #glide(target: Element) {
    const row = target.closest<HTMLElement>(".login");
    const mark = this.#root.querySelector<HTMLElement>(".glide");
    if (!row || !mark) return;
    const first = !mark.style.opacity;
    if (first) mark.style.transition = "none";
    mark.style.transform = `translateY(${row.offsetTop}px)`;
    if (first) {
      mark.getBoundingClientRect();
      mark.style.transition = "";
    }
    mark.style.opacity = "1";
  }

  /** Finds out how wide the bar is when it is small and when it is open. Its right edge has to stay where it is. */
  measure() {
    const words = this.#bar.querySelector<HTMLElement>(".words");
    if (!this.#shown || !words || !this.#face) return;
    const { code, act, small } = this.#face;
    const bar = this.#bar;
    bar.classList.add("sizing");
    const natural = (part: Element) => {
      (part as HTMLElement).style.width = "max-content";
      const width = (part as HTMLElement).offsetWidth + 1;
      (part as HTMLElement).style.width = "";
      return width;
    };
    const title = natural(words.firstElementChild!);
    const rest = Math.min(title, 180);
    // The seconds of a code get a second digit again.
    const full = Math.max(180, Math.min(Math.max(title, natural(words.lastElementChild!) + (code ? 10 : 0)), act ? 250 : 300));
    bar.style.setProperty("--rest", `${rest}px`);
    bar.style.setProperty("--full", `${full}px`);
    const others = bar.offsetWidth - words.offsetWidth;
    this.#widths.textContent = `:host { --half: ${(others + (small && matchMedia("(hover: hover)").matches ? rest : full)) / 2}px !important; --wide: ${others + full}px !important; }`;
    bar.getBoundingClientRect();
    bar.classList.remove("sizing");
  }

  #look(event: PointerEvent) {
    const eyes = this.#shown && !this.#bar.classList.contains("still") && this.#root.querySelector<SVGElement>(".eyes");
    if (!eyes) return;
    const { left, top, width, height } = eyes.getBoundingClientRect();
    const toward = (distance: number, most: number) => Math.max(-most, Math.min(most, distance / 45));
    for (const iris of eyes.querySelectorAll<SVGElement>(".iris")) {
      iris.style.translate = `${toward(event.clientX - left - width / 2, 7)}px ${toward(event.clientY - top - height / 2, 5)}px`;
    }
  }

  #draw() {
    const face = this.#face;
    if (!face) return;
    const { title, text, act, extra, shut, code, left, rows, small, sign } = face;
    // A code counts down each second. Only what changed is touched, so that the focus stays.
    const shape = JSON.stringify([act, extra, shut, code, rows, small, sign, this.#open, left === undefined, !code && [title, text]]);
    const changed = shape !== this.#drawn;
    const focus = (this.#root.activeElement as HTMLElement | null)?.dataset.do;
    if (changed) {
      this.#drawn = shape;
      const open = this.#open && !!rows;
      const words = make("span", { class: "words" }, make("b"), make("span", { class: "small" }));
      const parts: Element[] = [...sign ? [icon(`sign ${sign}`, SIGNS[sign])] : [], words];
      const middle = rows
        ? make("button", { class: "text", "data-do": "list", "aria-expanded": String(open) }, ...parts, make("span", { class: "count" }, String(rows.length)), icon("arrow", "m6 9 6 6 6-6"))
        : make("div", { class: "text", role: "status" }, ...parts);
      if (code) middle.classList.add("code");
      const top = make("div", { class: "top" }, middle, ...extra ? [make("button", { class: "extra", "data-do": "extra" }, extra)] : [],
        make("button", { class: "close", "data-do": "close", "aria-label": "Close" }, icon("", "M18 6 6 18M6 6l12 12")));
      if (act) top.append(pane("act", "button", { class: act.lit ? "lit" : "", "data-do": "act", "aria-disabled": String(!!act.busy) }, document.createTextNode(act.name)));
      const hull = pane("hull", "div", {}, top);
      if (left !== undefined) hull.querySelector(".edge")!.append(svg("path", { class: "lit", pathLength: "100" }));
      if (open) {
        const does = act?.name ?? "Fill";
        const logins = rows.map(({ id, title, text }) => make("button", { class: "login", "data-do": "row", "data-id": id },
          make("span", { class: "letter", "aria-hidden": "true" }, [...title.trim()][0]?.toUpperCase() ?? "?"),
          make("span", {}, make("b", {}, title), make("span", { class: "small" }, text)),
          make("span", { class: "go", "aria-hidden": "true" }, does, make("kbd", {}, "↵"))));
        hull.append(make("div", { class: "fold" }, make("div", {},
          make("div", { class: "scroll" }, make("div", { class: "list" }, make("i", { class: "glide" }), ...logins)),
          make("div", { class: "keys", "aria-hidden": "true" }, key("↑↓", "Choose"), key("↵", does), key("Esc", "Close")))));
      }
      this.#bar.classList.toggle("wide", !small || open);
      this.#bar.replaceChildren(this.#defs, pane("guard", "div", { class: shut ? "shut" : "" }, eyes()), hull);
    }
    const words = this.#bar.querySelector(".words")!;
    words.firstElementChild!.textContent = title;
    words.lastElementChild!.textContent = text;
    if (left !== undefined) this.#bar.querySelector(".lit:not(.act)")!.setAttribute("stroke-dasharray", `${left * 100} 101`);
    if (changed) {
      this.measure();
      this.#sizes.disconnect();
      const panes = [...this.#bar.querySelectorAll<HTMLElement>(".pane")];
      for (const pane of panes) this.#sizes.observe(pane);
      fit(panes);
      if (focus) this.#root.querySelector<HTMLElement>(`[data-do=${focus}]`)?.focus();
    }
  }
}
