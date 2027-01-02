// The guardian's shapes, and the colours of the app.
import theme from "../../desktop/src/theme.css";
import type { Look } from "./bindings/Look";

const SVG = "http://www.w3.org/2000/svg";
const LIDS = "M44 99Q60 118 84 111M156 99Q140 118 116 111";
const EYES = ["M40 90 88 103 81 119 55 114Z", "M160 90 145 114 119 119 112 103Z"];
const FACE = "M96 131H46L38 112 24 92 28 76 86 84 96 93.3ZM104 93.3 114 84 172 76 176 92 162 112 154 131H104Z";
const CROWN = {
  open: "M70 77 36 69 26 38 38 10 49 36 66 50ZM130 77 134 50 151 36 162 10 174 38 164 69ZM27 76 8 52 10 30 22 48ZM173 76 178 48 190 30 192 52ZM100 0 119 36 113 63 100 79 87 63 81 36Z",
  shut: "M86 76 38 70 30 48 60 54ZM114 76 162 70 170 48 140 54ZM100 36 113 56 100 80 87 56Z",
};
/** Drawn by hand for 16 pixels. */
const SMALL = {
  face: "M2 8H7.5V14H4L2 11ZM8.5 8H14V11L12 14H8.5Z",
  open: "M8 1 10 4 9 7H7L6 4ZM2 2 5 4V7H3L1 5ZM14 2 11 4V7H13L15 5Z",
  shut: "M8 3.5 9.5 5.5 8 7.5 6.5 5.5ZM2 5H5L6.5 7.3H3ZM14 5H11L9.5 7.3H13Z",
  eyes: "M3.5 10H6.5V12H4.5ZM12.5 10H9.5V12H11.5Z",
  sockets: "M3 9.5H7V12.5H4ZM13 9.5H9V12.5H12Z",
  lids: "M2 11H7M9 11H14",
};
const INK = "#07080d";

export const DEFAULT_LOOK: Look = { theme: "system", accent: "fusion", logo: "outline", less_motion: false, solid_panels: false };

/** The two colours of an accent. An older or newer app can name one that isn't in this theme. */
const coloursOf = (accent: string) => new RegExp(`\\[data-accent="${accent.replace(/\W/g, "")}"\\][^}]*--fill: (#\\w+)[^}]*--other: (#\\w+)`).exec(theme);

/** Sets the app's look on the element around everything that is drawn. */
export function dress(element: HTMLElement, look: Look | null) {
  const { theme, accent, less_motion, solid_panels } = look ?? DEFAULT_LOOK;
  const dark = theme === "system" ? matchMedia("(prefers-color-scheme: dark)").matches : theme !== "light";
  element.dataset.theme = dark ? "dark" : "light";
  element.dataset.accent = coloursOf(accent) ? accent : DEFAULT_LOOK.accent;
  element.classList.toggle("still", less_motion || matchMedia("(prefers-reduced-motion: reduce)").matches);
  element.classList.toggle("solid", solid_panels || matchMedia("(prefers-reduced-transparency: reduce)").matches);
}

export function svg(name: string, attributes: Record<string, string>, ...children: Element[]): SVGElement {
  const element = document.createElementNS(SVG, name);
  for (const [key, value] of Object.entries(attributes)) element.setAttribute(key, value);
  element.append(...children);
  return element;
}

export function eyes(): SVGElement {
  const open = EYES.map((d) => svg("path", { class: "iris", d }));
  return svg("svg", { class: "eyes", viewBox: "36 84 128 42", "aria-hidden": "true" }, ...open, svg("path", { class: "lids", d: LIDS }));
}

export type Mood = "open" | "locked" | "off";

/** The toolbar icon. It has no ground, so a dark edge keeps it readable on any toolbar. */
export function icon(size: number, mood: Mood, look: Look | null): ImageData {
  const { accent, logo } = look ?? DEFAULT_LOOK;
  const [, fill, other] = (coloursOf(accent) ?? coloursOf(DEFAULT_LOOK.accent)) as unknown as [string, string, string];
  const canvas = new OffscreenCanvas(size, size);
  const draw = canvas.getContext("2d")!;
  draw.lineJoin = "round";
  const small = size < 20;
  if (small) draw.scale(size / 16, size / 16);
  else {
    draw.scale(size / 200, size / 200);
    draw.translate(0, 35);
  }
  const paint = (d: string, { line, width = 0, inside }: { line?: string; width?: number; inside?: string }) => {
    const path = new Path2D(d);
    if (line) {
      draw.strokeStyle = line;
      draw.lineWidth = width;
      draw.stroke(path);
    }
    if (inside) {
      draw.fillStyle = inside;
      draw.fill(path);
    }
  };
  const grey = size < 40 ? "#8791a8" : "#566079";
  const open = mood === "open";
  const outline = logo === "outline" && !small;
  const shape = (d: string, colour: string) => {
    if (!outline) return paint(d, { line: INK, width: small ? 0.8 : size < 40 ? 7 : 4, inside: colour });
    paint(d, { line: INK, width: size < 40 ? 22 : 9, inside: INK });
    paint(d, { line: colour, width: size < 40 ? 9 : 4 });
  };
  shape(small ? SMALL.face : FACE, open ? fill : grey);
  const crown = open ? "open" : "shut";
  shape(small ? SMALL[crown] : CROWN[crown], mood === "off" ? grey : fill);
  if (open) {
    if (small) paint(SMALL.sockets, { inside: INK });
    paint(small ? SMALL.eyes : EYES.join(""), { line: small ? undefined : INK, width: size < 40 ? 9 : 6, inside: other });
  } else {
    draw.lineCap = small ? "butt" : "round";
    const lids = small ? SMALL.lids : LIDS;
    paint(lids, { line: INK, width: small ? 4 : size < 40 ? 32 : 20 });
    paint(lids, { line: mood === "off" ? "#e3e7ef" : fill, width: small ? 2 : size < 40 ? 19 : 11 });
  }
  return draw.getImageData(0, 0, size, size);
}
