// The two shapes of the window, the dashboard, the four ways to see the vault, and every choice of look.
import assert from "node:assert/strict";
import { test } from "node:test";

import { By, Key, PASSWORD, start, steps } from "./app.mjs";

const ITEMS = [
  ["Bakery orders", "reader@example.com", "bakery.example.com", "rye-Kettle-41!x oven", true],
  ["City library", "reader@example.com", "library.example.com", "Cedar?Lamp_208 tree", true],
  ["Home router", "admin", "192.0.2.1", "Cedar?Lamp_208 tree", false],
  ["Streaming", "family", "", "tulip77", false],
  ["Train tickets", "", "trains.example.com", "Maple~Coin=35 rail", false],
];

/** A vault with made-up items, and the dashboard on screen. */
async function filled(t) {
  const app = await start(t);
  const key = await app.createVault();
  await app.invoke(`
    for (const [title, username, url, value, favourite] of args[0]) {
      await call("save", { draft: {
        id: null, revision: 0, item_type: "login", title, username, urls: url ? [url] : [],
        fields: [{ name: "password", value, concealed: true }], notes: "", favourite, folder: null, tags: [],
      } });
    }
  `, ITEMS);
  await app.prefer({ theme: "dark" });
  return { app, key };
}

test("the window, the dashboard and the vault", async (t) => {
  const step = steps(t);
  const { app } = await filled(t);

  await step("the window is a small box while locked, and as large as before when open", async () => {
    assert.deepEqual(await app.size(), [1280, 820]);
    await app.resize(1100, 740);
    await app.press("Lock now");
    await app.see("Vault locked");
    await app.wait(async () => (await app.size())[0] < 500, 5000, "it did not shrink");
    const [width, height] = await app.size();
    const fits = await app.driver.executeScript("const box = document.querySelector('.box > .inside'); return box.scrollHeight <= box.clientHeight");
    assert.ok(fits && height < 760, `${width} × ${height}`);
    await app.unlock();
    await app.settled();
    assert.deepEqual(await app.size(), [1100, 740]);
    await app.resize(1280, 820);
  });

  await step("the window moves by its bar and by the logo, and not by its buttons", async () => {
    const stop = await app.manageWindows();
    const moved = async (point) => (await app.drag(point, [60, 40])).map((by) => by > 20);
    const middle = (css) => app.driver.executeScript("const at = document.querySelector(arguments[0]).getBoundingClientRect(); return [at.x + at.width / 2, at.y + at.height / 2]", css);
    await app.settled();
    // Between the search field and the next button.
    const gap = await app.driver.executeScript("const at = document.querySelector('.ask').getBoundingClientRect(); return [at.right + 6, at.y + at.height / 2]");
    assert.deepEqual(await moved(gap), [true, true], "by the bar");
    assert.deepEqual(await moved(await middle(".side-brand svg")), [true, true], "by the logo in the side bar");
    assert.deepEqual(await moved(await middle(".ask")), [false, false], "by the search field");
    await app.driver.executeScript("document.querySelector('dialog[open]')?.close()");
    await app.press("Lock now");
    await app.see("Vault locked");
    await app.wait(async () => (await app.size())[0] < 500, 5000, "it did not shrink");
    assert.deepEqual(await moved(await middle(".brand svg")), [true, true], "by the logo on the lock screen");
    stop();
    await app.unlock();
    await app.settled();
  });

  await step("the guardian closes its eyes while a hidden password is typed", async () => {
    await app.press("Lock now");
    await app.see("Vault locked");
    const hiding = async () => (await app.driver.findElements(By.css(".hiding"))).length;
    await app.fill("Master password", PASSWORD);
    await app.wait(hiding, 3000, "it looks");
    await app.press("Show master password");
    await app.wait(async () => !(await hiding()), 3000, "it does not look");
    await app.press("Unlock");
    await app.settled();
  });

  const inSight = (css) => app.driver.executeScript(`return [...document.querySelectorAll(arguments[0])].filter((row) => {
    const { x, y, width, height } = row.getBoundingClientRect();
    return width > 100 && height > 20 && row.contains(document.elementFromPoint(x + width / 2, y + height / 2));
  }).length`, css);
  const closed = (css) => app.wait(async () => !(await app.driver.findElements(By.css(css))).length, 3000, `it is still there: ${css}`);

  await step("the dashboard shows health, favourites and what was used last", async () => {
    await app.find(By.xpath("//h1[text()='Dashboard']"));
    await app.see("1 weak");
    await app.see("2 reused");
    await app.accessible("40-dashboard");
    await app.press("Copy username of Bakery orders");
    await app.see("Username of “Bakery orders” copied.");
    assert.equal(await app.clipboard(), "reader@example.com");
    await (await app.item("Train tickets")).click();
    await app.find(By.xpath("//h1[text()='Train tickets']"));
    await app.accessible("41-item");
    await app.press("Dashboard");
    const first = () => app.driver.executeScript("return document.querySelector('[aria-label=\"Used recently\"] li .title')?.textContent");
    await app.wait(async () => (await first()) === "Train tickets", 3000, "it is not first");
    await app.press("2 reused");
    await app.find(By.xpath("//h1[text()='Reused passwords']"));
    await app.item("Home router");
    await app.press("Dashboard");
  });

  await step("three new passwords, each strong in its own way", async () => {
    const made = () => app.driver.executeScript("return [...document.querySelectorAll('.three output')].map((output) => output.textContent)");
    await app.wait(async () => (await made()).every((text) => text), 5000, "no passwords");
    const before = await made();
    assert.equal(before[0].length, 20);
    assert.match(before[1], /^([a-z]+-){5}[a-z]+$/);
    assert.match(before[2], /^[a-hjkmnp-z2-9]{18}$/);
    await app.press("Make three others");
    await app.wait(async () => (await made()).every((text, i) => text && text !== before[i]), 5000, "they stay the same");
    const [, words] = await made();
    await app.press("Copy, easy to remember");
    await app.see("Password copied.");
    assert.equal(await app.clipboard(), words);
  });

  await step("the dashboard is arranged by its user, and stays so", async () => {
    const names = () => app.driver.executeScript("return [...document.querySelectorAll('.widget h2')].map((h2) => h2.textContent)");
    await app.press("Customise");
    await app.accessible("42-dashboard-customise");
    await app.press("Move Quick actions back");
    await app.press("Hide Recent activity");
    await app.press("Change the width of Favourites");
    await app.press("In this vault");
    const wanted = ["Quick actions", "Password health", "Used recently", "Favourites", "New passwords", "In this vault"];
    await app.wait(async () => JSON.stringify(await names()) === JSON.stringify(wanted), 3000, "not in that order");
    await app.press("Done");
    await app.press("Lock now");
    await app.see("Vault locked");
    await app.unlock();
    await app.settled();
    assert.deepEqual(await names(), wanted);
    await app.find(By.css(".widget.size-2[aria-label=Favourites]"));
    await app.press("Customise");
    await app.press("Reset layout");
    await app.press("Done");
    await app.wait(async () => (await names())[0] === "Password health", 3000, "it was not reset");
  });

  await step("the Security Centre leads to what is weak", async () => {
    await app.press("Security Centre");
    await app.see("1 weak");
    await app.see("Leaked passwords");
    await app.accessible("43-security");
    await app.press("Review");
    await app.find(By.xpath("//h1[text()='Streaming']"));
  });

  await step("only parts that an item has can be copied", async () => {
    const named = (name) => app.driver.findElements(By.css(`[aria-label="${name}"]`));
    await app.press("All items");
    await app.item("Streaming");
    assert.equal((await named("Copy website of Streaming")).length, 0);
    assert.equal((await named("Copy username of Train tickets")).length, 0);
    await (await app.item("Streaming")).click();
    await app.find(By.xpath("//h1[text()='Streaming']"));
    await app.press("Copy username of Streaming");
    await app.see("Username of “Streaming” copied.");
    await app.driver.actions().keyDown(Key.CONTROL).keyDown(Key.SHIFT).sendKeys("u").keyUp(Key.SHIFT).keyUp(Key.CONTROL).perform();
    await app.see("This item has no website.");
    assert.equal(await app.clipboard(), "family", "the clipboard stays as it was");
  });

  await step("each way to see the vault shows every item, and is kept for its place", async () => {
    await app.keys(Key.ESCAPE);
    await closed(".detail h1");
    for (const view of ["Table", "Grid", "List", "Split view", "Grid", "Table"]) {
      await app.pick("Show as", view);
      await app.find(By.css({ Table: ".items.as-table", Grid: ".items.grid", List: ".items.list", "Split view": ".items.split" }[view]));
      await app.wait(async () => (await inSight(".rows [data-id]")) === ITEMS.length, 3000, `items are missing in ${view}`);
    }
    await app.press("Favourites");
    await app.find(By.css(".items.split"));
    await app.press("All items");
    await app.find(By.css(".items.as-table"));
  });

  await step("the right button offers what can be done with an item", async () => {
    await app.driver.actions().contextClick(await app.item("Train tickets")).perform();
    await app.find(By.css("[role=menu]"));
    const offered = await app.driver.executeScript("return [...document.querySelectorAll('[role=menuitem] > span')].map((name) => name.textContent)");
    assert.deepEqual(offered, ["Open", "Copy password", "Copy website", "Add to favourites", "Move to Trash"]);
    await app.accessible("44-menu");
    await (await app.find(By.xpath("//*[@role='menuitem'][contains(., 'Add to favourites')]"))).click();
    await closed("[role=menu]");
    await app.find(By.xpath("//*[@data-id][.//*[text()='Train tickets']]//*[@aria-label='Favourite']"));
  });

  await step("the explorer folds, and stays folded", async () => {
    const open = (name) => app.driver.executeScript("return [...document.querySelectorAll('.group-head [aria-expanded]')].find((b) => b.textContent.startsWith(arguments[0])).getAttribute('aria-expanded')", name);
    assert.equal(await open("Categories"), "true");
    await (await app.find(By.xpath("//*[@class='group-head']/button[starts-with(., 'Categories')]"))).click();
    await app.wait(async () => (await open("Categories")) === "false", 3000, "it does not fold");
    await app.press("Close the vault explorer");
    await app.wait(async () => !(await inSight(".explorer .leaf")), 3000, "the explorer is still there");
    await app.press("Open the vault explorer");
    await app.wait(() => inSight(".explorer .leaf"), 3000, "the explorer does not come back");
    assert.equal(await open("Categories"), "false");
    await app.press("Collapse");
    await app.find(By.css(".sidebar.compact"));
    await app.accessible("45-compact-side-bar");
    await app.press("Expand side bar");
    await app.find(By.css(".sidebar:not(.compact)"));
    await (await app.item("Streaming")).click();
    await app.find(By.xpath("//h1[text()='Streaming']"));
  });

  await step("copying selected text never copies the password", async () => {
    await app.driver.executeScript("getSelection().selectAllChildren(document.querySelector('.detail .value'))");
    await app.shortcut("c");
    await app.driver.sleep(500);
    assert.notEqual(await app.clipboard(), "tulip77");
    await app.driver.executeScript("getSelection().removeAllRanges()");
    await app.shortcut("c");
    await app.see("Password of “Streaming” copied.");
    assert.equal(await app.clipboard(), "tulip77");
  });

  for (const view of ["Split view", "Grid", "List", "Table"]) {
    await step(`${view}, with the keyboard alone`, async () => {
      await app.keys(Key.ESCAPE);
      await closed(".detail h1");
      await app.pick("Show as", view);
      await app.accessible(`46-${view.toLowerCase().replace(" ", "-")}`);
      await app.driver.executeScript("document.activeElement.blur()");
      await app.keys(Key.ARROW_DOWN);
      if (view === "Grid") await app.keys(Key.ARROW_RIGHT, Key.ENTER);
      else if (view === "Split view") await app.keys(Key.ARROW_DOWN);
      else await app.keys(Key.ARROW_DOWN, Key.ENTER);
      await app.find(By.xpath("//main//h1[text()='City library']"));
      await app.shortcut("b");
      await app.see("Username of “City library” copied.");
      await app.driver.sleep(400);
      await app.accessible(`47-${view.toLowerCase().replace(" ", "-")}-item`);
    });
  }

  await step("the table sorts", async () => {
    const titles = () => app.driver.executeScript("return [...document.querySelectorAll('.rows [data-id] .texts .title')].map((e) => e.textContent)");
    await app.press("Strength");
    assert.equal((await titles())[0], "Streaming");
    await app.driver.findElement(By.xpath("//*[@aria-sort='ascending']/button")).click();
    assert.equal((await titles()).at(-1), "Streaming");
  });
});

test("every look is readable", async (t) => {
  const step = steps(t);
  const { app } = await filled(t);
  for (const theme of ["Dark", "Light"]) {
    for (const accent of ["Cyber Fusion", "Neon Synth", "Arctic", "Matrix", "Ember"]) {
      await step(`${theme}, ${accent}`, async () => {
        await app.settings("Appearance");
        await app.pick("Theme", theme);
        await (await app.find(By.xpath(`//label[.//b[text()='${accent}']]/input`))).click();
        await app.wait(async () => (await app.driver.executeScript("return document.documentElement.dataset.accent")) === accent.split(" ").at(-1).toLowerCase(), 5000);
        await app.press("Dashboard");
        await app.item("City library");
        await app.driver.sleep(350);
        await app.accessible(`50-${theme}-${accent}`.toLowerCase().replaceAll(" ", "-"));
      });
    }
  }
  await step("a schedule changes the theme by the clock", async () => {
    await app.settings("Appearance");
    await app.pick("Theme", "Scheduled");
    const theme = () => app.driver.executeScript("return document.documentElement.dataset.theme");
    const clock = (minutes) => new Date(Date.now() + minutes * 60_000).toTimeString().slice(0, 5);
    await app.find(By.css("input[type=time]"));
    await app.invoke(`
      const { preferences } = await call("status");
      await call("update_preferences", { preferences: { ...preferences, light_from: args[0], light_to: args[1] } });
    `, clock(-10), clock(10));
    await app.choose("Text size", "110%");
    await app.wait(async () => (await theme()) === "light", 3000, "it is not light");
    await app.invoke(`
      const { preferences } = await call("status");
      await call("update_preferences", { preferences: { ...preferences, light_from: args[0], light_to: args[1] } });
    `, clock(10), clock(20));
    await app.choose("Text size", "100%");
    await app.wait(async () => (await theme()) === "dark", 3000, "it is not dark");
  });
  for (const density of ["Compact", "Spacious"]) {
    await step(`${density}, on every page`, async () => {
      await app.settings("Appearance");
      await app.pick("Density", density);
      for (const page of ["Dashboard", "Vault", "Password generator", "Security Centre", "Backups"]) {
        await app.press(page);
        await app.driver.sleep(250);
        await app.accessible(`51-${density}-${page}`.toLowerCase().replaceAll(" ", "-"));
      }
    });
  }
  await step("a normal window has no buttons of its own, and a solid ground", async () => {
    await app.settings("General");
    await (await app.input("Use a normal window")).click();
    await app.wait(async () => !(await app.driver.findElements(By.css(".window-buttons"))).length, 5000, "they are still there");
    await app.press("Lock now");
    await app.see("Vault locked");
    await app.find(By.css("html.opaque"));
    await app.accessible("60-normal-window");
  });
});
