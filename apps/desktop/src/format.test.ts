import { expect, test } from "vitest";

import { ago, clock, count, duration, halves, size } from "./format";

test("durations", () => {
  expect([0, 59, 60, 272, 300, 3600].map(duration)).toEqual([
    "0 s", "59 s", "1 min", "4 min 32 s", "5 min", "60 min",
  ]);
});

test("times ago", () => {
  const now = 1_800_000_000;
  expect(ago(now - 20, now)).toBe("just now");
  expect(ago(now - 720, now)).toBe("12 minutes ago");
  expect(ago(now - 7200, now)).toBe("2 hours ago");
  expect(ago(now - 86_400, now)).toBe("yesterday");
});

test("amounts", () => {
  expect(count(1, "item")).toBe("1 item");
  expect(count(0, "copy", "copies")).toBe("0 copies");
  expect(size(20_480)).toBe("21 KB");
  expect(size(2_500_000)).toBe("2.5 MB");
});

test("the clock and one-time codes", () => {
  expect([0, 9, 272, 3600].map(clock)).toEqual(["0:00", "0:09", "4:32", "60:00"]);
  expect(["492039", "4920391", "49203917"].map(halves)).toEqual(["492 039", "4920 391", "4920 3917"]);
});
