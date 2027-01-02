// Puts values into fields as if somebody typed them, so that the website's own scripts notice.
import { around, visible } from "./fields";

export interface Step {
  field: HTMLInputElement;
  value: string;
}

/** Whether the field is in the window, with every frame around it. */
function onScreen(field: HTMLInputElement): boolean {
  for (let part: Element | null = field; part; part = part.ownerDocument.defaultView?.frameElement ?? null) {
    const view = part.ownerDocument.defaultView;
    if (!view) return false;
    const { left, top, right, bottom } = part.getBoundingClientRect();
    if (right <= 0 || bottom <= 0 || left >= view.innerWidth || top >= view.innerHeight) return false;
  }
  return true;
}

function type({ field, value }: Step) {
  const key = { bubbles: true, composed: true, key: "Unidentified" };
  field.focus({ preventScroll: true });
  field.dispatchEvent(new KeyboardEvent("keydown", key));
  field.value = value;
  field.dispatchEvent(new InputEvent("input", { bubbles: true, composed: true, inputType: "insertText", data: value }));
  field.dispatchEvent(new KeyboardEvent("keyup", key));
  field.dispatchEvent(new Event("change", { bubbles: true }));
}

/** Returns what was there before, or nothing if a field is hidden. Then nothing is filled. */
export function fill(steps: Step[]): Step[] | null {
  for (const { field } of steps) field.scrollIntoView({ block: "nearest", inline: "nearest", behavior: "instant" });
  const before: Step[] = [];
  for (const step of steps) {
    const { field } = step;
    // The website's scripts run after each one, and may change the rest.
    if (!field.isConnected || field.disabled || !visible(field) || !onScreen(field)) {
      undo(before);
      return null;
    }
    before.push({ field, value: field.value });
    type(step);
  }
  return before;
}

export function undo(before: Step[]) {
  for (const step of before) if (step.field.isConnected) type(step);
}

/** An open dialog around a field. Nothing outside of it can be clicked. */
export function dialogAround(field?: Element): Element | null {
  for (let part: Element | null = field ?? null; part; part = around(part)) {
    if (part.ownerDocument === document && part.matches("dialog:modal")) return part;
  }
  return null;
}
