import { expect, test } from "vitest";

import { arcs } from "./hexagon";

test("the parts fill the line in order, with gaps between them", () => {
  const [good, weak, , old] = arcs([7, 1, 0, 1]);
  expect(good).toEqual({ from: 0, length: 70 - 1.5 });
  expect(weak).toEqual({ from: 70, length: 10 - 1.5 });
  expect(old).toEqual({ from: 80, length: 10 - 1.5 });
});

test("one weak password among thousands still shows", () => {
  const [good, weak] = arcs([9999, 1]);
  expect(weak!.length).toBeGreaterThanOrEqual(2);
  expect(weak!.from + weak!.length).toBeLessThanOrEqual(90);
  expect(good!.length).toBeGreaterThan(80);
});

test("a single part closes the line, and nothing draws nothing", () => {
  expect(arcs([4, 0, 0])[0]).toEqual({ from: 0, length: 90 });
  expect(arcs([0, 0]).every((arc) => arc.length === 0)).toBe(true);
});
