import { Code, KeyRound, type LucideIcon, Shapes, StickyNote } from "lucide-react";

import type { View } from "../bindings/View";

export type ItemType = "login" | "note" | "api_key" | "custom";

export const TYPES: Record<ItemType, { one: string; many: string; icon: LucideIcon }> = {
  login: { one: "Login", many: "Logins", icon: KeyRound },
  note: { one: "Note", many: "Notes", icon: StickyNote },
  api_key: { one: "API key", many: "API keys", icon: Code },
  custom: { one: "Other", many: "Other items", icon: Shapes },
};

export const typeOf = (itemType: string) => TYPES[itemType as ItemType] ?? TYPES.custom;

/** The field that each type keeps its main secret in. */
export const MAIN_FIELD: Partial<Record<string, { name: string; label: string }>> = {
  login: { name: "password", label: "Password" },
  api_key: { name: "key", label: "Key" },
};

/** The field that holds the key of an item's one-time codes. Rust knows it by the same name. */
export const CODE_FIELD = "one-time code";

export function fieldLabel(name: string): string {
  if (name === CODE_FIELD) return "One-time code";
  const main = Object.values(MAIN_FIELD).find((field) => field?.name === name);
  return main?.label ?? name;
}

export const sameView = (a: View, b: View) => JSON.stringify(a) === JSON.stringify(b);
