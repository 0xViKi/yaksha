// How the bar moves and fits. No app and no extension: only the bar on an empty page.
import assert from "node:assert/strict";
import { join } from "node:path";
import { after, before, test } from "node:test";

import { build } from "esbuild";

import { launch } from "./browser.mjs";

const LOOK = { theme: "dark", accent: "fusion", logo: "outline", less_motion: false, solid_panels: false };
const ROWS = ["mara", "desk", "reader"].map((name) => ({ id: name, title: name, text: `${name}@library.test` }));
const LOGIN = { title: "Mara", text: "mara@library.test", act: { name: "Fill", lit: true }, rows: ROWS, small: true };
const MESSAGES = [
  { title: "This is not library.test", text: "It only looks like it. Nothing is filled.", sign: "warn" },
  { title: "Vault locked", text: "Unlock to see your logins", shut: true, act: { name: "Unlock", lit: true } },
  { title: "Click the field for the code", text: "Or skip it if there is none", act: { name: "Skip", lit: false } },
];

let browser, page;
before(async () => {
  const { outputFiles } = await build({
    stdin: { contents: 'import { Bar } from "./src/bar"; globalThis.Bar = Bar;', resolveDir: join(import.meta.dirname, "..") },
    bundle: true, write: false, format: "iife", loader: { ".css": "text" },
  });
  browser = await launch();
  page = await browser.newPage();
  // The bar's inside is closed to every page. This test has to see it.
  await page.addInitScript(() => {
    const attach = Element.prototype.attachShadow;
    Element.prototype.attachShadow = function () { return globalThis.inside = attach.call(this, { mode: "open" }); };
  });
  await page.addInitScript({ content: outputFiles[0].text });
  await page.route("https://bar.test/", (route) => route.fulfill({ contentType: "text/html", body: "<!doctype html><body></body>" }));
});
after(() => browser.close());

async function show(face, width = 1000) {
  await page.setViewportSize({ width, height: 700 });
  await page.mouse.move(5, 600);
  await page.goto("https://bar.test/");
  await page.evaluate(([face, look]) => {
    globalThis.clicks = [];
    globalThis.bar = new Bar((click) => clicks.push(click));
    bar.show(face, look, document.body);
  }, [face, LOOK]);
  await page.waitForTimeout(600);
}
const box = (part) => page.locator(part).boundingBox();
const near = (a, b, what) => assert.ok(Math.abs(a - b) <= 1, `${what}: ${a}, not ${b}`);

test("it is small and in the middle, and opens to the left", async () => {
  await show(LOGIN);
  const small = await box(".bar");
  near(small.x + small.width / 2, 500, "the middle");
  assert.ok(small.width < 360, `${small.width} wide`);
  const fill = await box(".act");
  await page.mouse.move(fill.x + 40, fill.y + 20);
  await page.waitForTimeout(400);
  const open = await box(".bar");
  assert.ok(open.width > small.width + 80, `${open.width} wide`);
  near((await box(".act")).x, fill.x, "Fill after it opened");
  assert.equal(await page.locator(".words .small").evaluate((text) => getComputedStyle(text).opacity), "1");
  await page.locator("button.text").click();
  await page.waitForTimeout(400);
  near((await box(".act")).x, fill.x, "Fill after the accounts unfolded");
  assert.equal(await page.locator(".login").count(), 3);
  await page.locator(".login").nth(1).click();
  assert.deepEqual(await page.evaluate("clicks"), [{ type: "row", id: "desk" }]);
});

test("Fill works where it is seen first", async () => {
  await show(LOGIN);
  const fill = await box(".act");
  await page.mouse.click(fill.x + fill.width / 2, fill.y + fill.height / 2);
  assert.deepEqual(await page.evaluate("clicks"), [{ type: "act" }]);
});

test("quick keys choose an account", async () => {
  await show(LOGIN);
  await page.evaluate("bar.focus()");
  for (const key of ["ArrowDown", "ArrowDown", "Enter"]) await page.keyboard.press(key);
  assert.deepEqual(await page.evaluate("clicks"), [{ type: "row", id: "desk" }]);
});

test("nothing is cut off or outside the window", async () => {
  for (const width of [320, 375, 600, 1000]) for (const face of [LOGIN, ...MESSAGES]) {
    await show(face, width);
    if (face.rows) await page.locator("button.text").click();
    await page.waitForTimeout(300);
    const { x, width: wide } = await box(".bar");
    assert.ok(x >= 9 && x + wide <= width - 9, `${face.title} at ${width}: from ${x} to ${x + wide}`);
    if (face.rows) continue;
    const cut = await page.locator(".words > *").evaluateAll((all) => all.filter((one) => one.scrollWidth > one.clientWidth + 1 || one.scrollHeight > one.clientHeight + 1).map((one) => one.textContent));
    assert.deepEqual(cut, [], `at ${width}`);
  }
});
