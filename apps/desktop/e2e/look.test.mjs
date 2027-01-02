// The two shapes of the window, the four layouts, and every choice of look.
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

/** A vault with made-up items, and the hub on screen. */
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

test("the window and the vault layouts", async (t) => {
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
    assert.deepEqual(await moved(await middle(".rail svg")), [true, true], "by the logo in the side bar");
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

  await step("the hub shows favourites, health and what was used last", async () => {
    await app.see("1 weak");
    await app.see("2 reused");
    await app.accessible("40-hub");
    await app.press("Copy username of Bakery orders");
    await app.see("Username of “Bakery orders” copied.");
    assert.equal(await app.clipboard(), "reader@example.com");
    const train = await app.item("Train tickets");
    await train.click();
    await app.find(By.xpath("//h1[text()='Train tickets']"));
    await app.accessible("41-hub-item");
    await app.keys(Key.ESCAPE);
    await app.wait(async () => !(await app.driver.findElements(By.css(".detail"))).length, 3000, "the item did not close");
    const first = () => app.driver.executeScript("return document.querySelector('.recent li .title')?.textContent");
    await app.wait(async () => (await first()) === "Train tickets", 3000, "it is not first");
    await app.press("2 reused");
    await app.see("Reused passwords");
    await app.see("2 items");
    await app.item("Home router");
    await app.press("Home");
  });

  await step("only parts that an item has can be copied", async () => {
    const named = (name) => app.driver.findElements(By.css(`[aria-label="${name}"]`));
    await app.press("All items");
    await app.item("Streaming");
    assert.equal((await named("Copy website of Streaming")).length, 0);
    assert.equal((await named("Copy username of Train tickets")).length, 0);
    await (await app.item("Streaming")).click();
    await app.find(By.xpath("//h1[text()='Streaming']"));
    await app.driver.actions().keyDown(Key.CONTROL).keyDown(Key.SHIFT).sendKeys("u").keyUp(Key.SHIFT).keyUp(Key.CONTROL).perform();
    await app.see("This item has no website.");
    assert.equal(await app.clipboard(), "reader@example.com", "the clipboard stays as it was");
  });

  await step("changing between tiles and table keeps every item in sight", async () => {
    await app.keys(Key.ESCAPE);
    const inSight = () => app.driver.executeScript(`return [...document.querySelectorAll(".rows [data-id]")].filter((row) => {
      const { x, y, width, height } = row.getBoundingClientRect();
      return width > 100 && height > 20 && row.contains(document.elementFromPoint(x + width / 2, y + height / 2));
    }).length`);
    for (const list of ["Table", "Tiles", "Table", "Tiles"]) {
      await app.driver.findElement(By.xpath(`//label[normalize-space(.)='${list}']`)).click();
      await app.find(By.css(list === "Table" ? ".table-head" : ".item-tile"));
      await app.wait(async () => (await inSight()) === ITEMS.length, 3000, `items are missing in ${list}`);
    }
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

  for (const layout of ["tiles", "focus", "table"]) {
    await step(`${layout}, with the keyboard alone`, async () => {
      await app.prefer({ layout });
      await app.see("All items");
      await app.accessible(`42-${layout}`);
      await app.keys(Key.ARROW_DOWN);
      if (layout === "tiles") await app.keys(Key.ARROW_RIGHT, Key.ENTER);
      else await app.keys(Key.ARROW_DOWN);
      await app.find(By.xpath("//main//h1[text()='City library']"));
      await app.shortcut("b");
      await app.see("Username of “City library” copied.");
      await app.driver.sleep(400);
      await app.accessible(`43-${layout}-item`);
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
  const looks = [
    { accent: "Cyan", panels: "Neon", buttons: "Soft", logo: "Filled" },
    { accent: "Lime", panels: "Frame", buttons: "Capsule", logo: "Outline" },
    { accent: "Plasma", panels: "Notch", buttons: "Slant", logo: "Filled" },
    { accent: "Magenta", panels: "Neon", buttons: "Light edge", logo: "Outline" },
    { accent: "Solar", panels: "Frame", buttons: "Soft", logo: "Filled" },
    { accent: "Ember", panels: "Notch", buttons: "Capsule", logo: "Outline" },
    { accent: "Violet", panels: "Notch", buttons: "Light edge", logo: "Outline" },
  ];
  for (const theme of ["Dark", "Light"]) {
    for (const { accent, panels, buttons, logo } of looks) {
      await step(`${theme}, ${accent}, ${panels}, ${buttons}`, async () => {
        await app.press("Settings");
        for (const [label, choice] of [["Theme", theme], ["Colour", accent], ["Panels", panels], ["Buttons", buttons], ["Logo", logo]]) {
          await app.pick(label, choice);
        }
        await app.wait(async () => (await app.driver.executeScript("return document.documentElement.dataset.accent")) === accent.toLowerCase(), 5000);
        await app.press("Home");
        await app.item("City library");
        await app.driver.sleep(350);
        await app.accessible(`50-${theme}-${accent}`.toLowerCase());
      });
    }
  }
  await step("a normal window has no buttons of its own, and a solid ground", async () => {
    await app.press("Settings");
    await (await app.input("Use a normal window")).click();
    await app.wait(async () => !(await app.driver.findElements(By.css(".window-buttons"))).length, 5000, "they are still there");
    await app.press("Lock now");
    await app.see("Vault locked");
    await app.find(By.css("html.opaque"));
    await app.accessible("60-normal-window");
  });
});
