import { expect, test } from "vitest";

import type { Row } from "../bindings/Row";
import { recent, sorted } from "./sort";

const row = (id: string, modified: number, part: Partial<Row> = {}): Row => ({
  id, title: id, subtitle: "", item_type: "login", favourite: false, website: "", modified, has_username: false, has_password: true, has_code: false,
  strength: null, ...part,
});
const ids = (rows: Row[]) => rows.map((row) => row.id).join("");

test("each column sorts both ways", () => {
  const rows = [row("a", 3, { strength: "strong" }), row("B", 1, { strength: "weak" }), row("c", 2)];
  expect(ids(sorted(rows, { by: "title", up: true }))).toBe("aBc");
  expect(ids(sorted(rows, { by: "title", up: false }))).toBe("cBa");
  expect(ids(sorted(rows, { by: "modified", up: false }))).toBe("acB");
  expect(ids(sorted(rows, { by: "strength", up: true }))).toBe("cBa");
});

test("recent items are the used ones, then the newest changes", () => {
  const rows = [row("a", 1), row("b", 2), row("c", 3), row("d", 4)];
  expect(ids(recent(rows, ["a", "gone", "c"], 3))).toBe("acd");
  expect(ids(recent(rows, [], 2))).toBe("dc");
});
