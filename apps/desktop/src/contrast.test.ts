// Checks every colour pair of the style sheet against WCAG 2.2 AA, in each theme and accent.
import { describe, expect, test } from "vitest";

import css from "./theme.css?raw";

type Colour = [number, number, number];

function block(selector: string): Record<string, string> {
  const body = css.split(`${selector} {`)[1]?.split("}")[0] ?? "";
  return Object.fromEntries([...body.matchAll(/--([\w-]+):\s*([^;]+);/g)].map((found) => [found[1], found[2]]));
}

/** Understands hex values, var() and color-mix() in sRGB. */
function resolve(value: string, tokens: Record<string, string>): Colour {
  const name = /^var\(--([\w-]+)\)$/.exec(value)?.[1];
  if (name) return resolve(tokens[name] ?? "missing", tokens);
  const mix = /^color-mix\(in srgb, (.+?) ([\d.]+)%, (.+)\)$/.exec(value);
  if (mix) return blend(resolve(mix[1]!, tokens), resolve(mix[3]!, tokens), Number(mix[2]) / 100);
  const hex = /^#([\da-f]{2})([\da-f]{2})([\da-f]{2})$/.exec(value);
  if (!hex) throw new Error(`Not a colour: ${value}`);
  return [1, 2, 3].map((i) => parseInt(hex[i]!, 16)) as Colour;
}

const blend = (a: Colour, b: Colour, part: number) => a.map((value, i) => value * part + b[i]! * (1 - part)) as Colour;

function luminance(colour: Colour): number {
  const [r, g, b] = colour.map((value) => {
    const part = value / 255;
    return part <= 0.04045 ? part / 12.92 : ((part + 0.055) / 1.055) ** 2.4;
  }) as Colour;
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

function contrast(a: Colour, b: Colour): number {
  const [light, dark] = [luminance(a), luminance(b)].sort((a, b) => b - a) as [number, number];
  return (light + 0.05) / (dark + 0.05);
}

const INKS = ["text", "muted", "accent", "good", "warn", "bad"];
const GROUNDS = ["panel", "panel-low", "panel-hot", "panel-hot-low", "control", "field"];
const TEXT: [string, string][] = [
  ...INKS.flatMap((ink) => GROUNDS.map((ground): [string, string] => [ink, ground])),
  ...["selected", "control-hot"].flatMap((ground) => ["text", "muted"].map((ink): [string, string] => [ink, ground])),
  ...["digit", "symbol", "text"].map((ink): [string, string] => [ink, "control"]),
  ...["text", "muted", "accent", "warn"].map((ink): [string, string] => [ink, "visor"]),
  ["text", "bg"], ["muted", "bg"], ["on-fill", "fill"], ["on-fill", "fill-hot"],
];
/** Outlines, focus rings and the logo. */
const GRAPHICS: [string, string][] = [
  ["outline", "panel"], ["outline", "panel-low"], ["outline", "field"], ["logo", "panel"], ["logo", "panel-low"], ["eyes", "panel"], ["eyes", "panel-low"],
  ["edge-hot", "panel"], ["text", "panel-hot"],
];

const accents = [...css.matchAll(/\[data-accent="(\w+)"\]/g)].map((found) => found[1]!);

test("all seven accents are there", () => expect(accents).toHaveLength(7));

describe.each(["dark", "light"])("%s", (theme) => {
  test.each(accents)("%s", (accent) => {
    const tokens = { ...block(`[data-theme="${theme}"]`), ...block(`[data-accent="${accent}"]`) };
    const colour = (name: string) => resolve(`var(--${name})`, tokens);
    const dim = Number(tokens.dim);
    const failed: string[] = [];
    const check = (ink: string, ground: string, least: number, dimmed: boolean) => {
      // A dimmed panel lets the window's ground through its text and its own ground alike.
      const seen = (name: string) => (dimmed ? blend(colour(name), colour("bg"), dim) : colour(name));
      const found = contrast(seen(ink), seen(ground));
      if (found < least) failed.push(`${ink} on ${ground}${dimmed ? ", dimmed" : ""}: ${found.toFixed(2)}`);
    };
    for (const dimmed of [false, true]) {
      for (const [ink, ground] of TEXT) {
        // What is under the pointer is never dimmed.
        if (!dimmed || !ground.includes("hot")) check(ink, ground, 4.5, dimmed);
      }
    }
    for (const [ink, ground] of GRAPHICS) check(ink, ground, 3, false);
    expect(failed).toEqual([]);
  });
});
