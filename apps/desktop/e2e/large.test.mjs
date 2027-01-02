import assert from "node:assert/strict";
import { test } from "node:test";

import { By, start } from "./app.mjs";

const ITEMS = 10_000;

test("10,000 items stay quick", async (t) => {
  const app = await start(t);
  await app.createVault();
  await app.driver.manage().setTimeouts({ script: 300_000 });
  await app.invoke(`
    for (let i = 0; i < args[0]; i++) {
      await call("save", { draft: {
        id: null, revision: 0, item_type: "login", title: "Site " + String(i).padStart(5, "0"), username: "user" + i,
        urls: ["site" + i + ".example.com"], fields: [{ name: "password", value: "made up " + i, concealed: true }],
        notes: "", favourite: false, folder: null, tags: [],
      } });
    }
  `, ITEMS);
  await app.press("Lock now");
  await app.unlock();
  await app.settled();
  const counting = Date.now();
  await app.wait(async () => (await app.driver.findElement(By.css(".health")).getText()).includes("of 10000 good"), 60_000, "not all were checked");
  await app.gone("Checking your passwords.");
  t.diagnostic(`checking every password took another ${Date.now() - counting} ms`);
  await app.press("All items");
  await app.see("10,000 items");

  const rows = await app.driver.findElements(By.css("[data-id]"));
  assert.ok(rows.length < 60, `${rows.length} items are drawn`);
  await app.accessible("30-large");

  const search = await app.driver.findElement(By.css("input[type=search]"));
  const started = Date.now();
  await search.sendKeys("site 04321");
  await app.wait(async () => (await app.driver.findElements(By.css("[data-id]"))).length === 1, 5000);
  t.diagnostic(`typing and searching took ${Date.now() - started} ms`);
  assert.ok(Date.now() - started < 2000);

  const listing = await app.invoke(`
    const start = performance.now();
    await call("browse", { query: { view: { kind: "all" }, text: "" } });
    return performance.now() - start;
  `);
  t.diagnostic(`listing everything took ${Math.round(listing)} ms`);
  assert.ok(listing < 500);
});
