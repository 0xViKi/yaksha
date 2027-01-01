import { expect, test } from "vitest";

import { choices, nearest } from "./nearest";

test("an impossible amount becomes the nearest possible one", () => {
  expect(nearest(7, 8, 128, 1)).toBe(8);
  expect(nearest(500, 8, 128, 1)).toBe(128);
  expect(nearest(20.4, 8, 128, 1)).toBe(20);
  expect([12, 13, 14, 17, 23, 99].map((typed) => nearest(typed, 12, 24, 3))).toEqual([12, 12, 15, 18, 24, 24]);
});

test("the choices are named", () => {
  expect(choices(8, 128, 1)).toBe("From 8 to 128.");
  expect(choices(12, 24, 3)).toBe("12, 15, 18, 21 or 24.");
});
