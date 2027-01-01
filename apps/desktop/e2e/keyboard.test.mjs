// Without a mouse, in the light theme, and at the sizes people with weak eyesight use.
import assert from "node:assert/strict";
import { test } from "node:test";

import { By, Key, PASSWORD, start, steps } from "./app.mjs";

const focused = (app) => app.driver.executeScript(`
  const element = document.activeElement;
  return element.getAttribute("aria-label") || element.labels?.[0]?.textContent || element.textContent || "";
`);

/** Presses Tab until the focus is on that control. */
async function tabTo(app, name) {
  const passed = [];
  for (let i = 0; i < 60; i++) {
    const now = (await focused(app)).trim();
    if (now.startsWith(name)) return;
    passed.push(now.slice(0, 30));
    await app.keys(Key.TAB);
  }
  assert.fail(`Tab never reached ${name}. It passed ${passed.join(", ")}`);
}

test("everything works with the keyboard alone", async (t) => {
  const app = await start(t);
  const step = steps(t);
  await app.see("Welcome to Yaksha");

  await step("creating a vault", async () => {
    await tabTo(app, "Master password");
    await app.keys(PASSWORD);
    await tabTo(app, "Type it again");
    await app.keys(PASSWORD, Key.ENTER);
    await app.see("Where should the vault live?");
    await tabTo(app, "Next: backups");
    await app.keys(Key.ENTER);
    await app.see("Where should backups go?");
    await tabTo(app, "Next: recovery key");
    await app.keys(Key.ENTER);
    await app.find(By.css(".key-groups li"));
    const key = (await app.driver.executeScript(
      "return [...document.querySelectorAll('.scene .key-groups li')].map((li) => li.textContent)",
    )).join("-");
    await tabTo(app, "I have it");
    await app.keys(Key.ENTER);
    await app.find(By.css("textarea"));
    await app.keys(key);
    await app.see("14 of 14 groups right.");
    await app.keys(Key.ENTER);
    await app.see("“My vault” is ready");
    await app.keys(Key.ENTER);
    await app.see("Vault unlocked");
  });

  await step("adding, finding and copying items", async () => {
    for (const name of ["Bakery", "Cinema", "Dentist"]) {
      await app.shortcut("n");
      await app.find(By.xpath("//h1[text()='New item']"));
      await tabTo(app, "Name");
      await app.keys(name);
      await tabTo(app, "Password");
      await app.keys(`made up ${name}`, Key.ENTER);
      await app.find(By.xpath(`//h1[text()='${name}']`));
    }
    await app.shortcut("k");
    await app.wait(async () => (await focused(app)).startsWith("Find"), 5000);
    await app.keys("bak");
    await app.find(By.xpath("//*[@role='option'][@aria-selected='true'][contains(., 'Bakery')]"));
    await app.accessible("19-command-bar");
    await app.driver.actions().keyDown(Key.SHIFT).sendKeys(Key.ENTER).keyUp(Key.SHIFT).perform();
    await app.find(By.xpath("//h1[text()='Bakery']"));
    await app.shortcut("k");
    await app.keys("cine");
    await app.find(By.xpath("//*[@role='option'][@aria-selected='true'][contains(., 'Cinema')]"));
    await app.keys(Key.ENTER);
    await app.see("Password of “Cinema” copied.");
    assert.equal(await app.clipboard(), "made up Cinema");

    await app.shortcut("f");
    await app.wait(async () => (await focused(app)).startsWith("Filter"), 5000);
    await app.keys(Key.ARROW_DOWN, Key.END);
    await app.wait(async () => (await focused(app)).includes("Dentist"), 5000);
    await app.keys(Key.ENTER);
    await app.find(By.xpath("//h1[text()='Dentist']"));
    await app.shortcut("c");
    await app.see("Password of “Dentist” copied.");
    assert.equal(await app.clipboard(), "made up Dentist");
  });

  await step("a dialog takes the focus, and Escape gives it back", async () => {
    const before = await focused(app);
    await app.shortcut("g");
    await app.find(By.css("dialog[open] output:not(:empty)"));
    for (let i = 0; i < 15; i++) {
      await app.keys(Key.TAB);
      const outside = await app.driver.executeScript(
        "const a = document.activeElement; return a !== document.body && !a.closest('dialog')",
      );
      assert.equal(outside, false, "the focus left the dialog");
    }
    await app.keys(Key.ESCAPE);
    await app.wait(async () => !(await app.driver.findElements(By.css("dialog"))).length, 5000);
    assert.equal(await focused(app), before);
  });

  await step("light theme, large text, solid panels and narrow windows", async () => {
    await app.shortcut(",");
    await app.press("Look");
    await app.pick("Theme", "Light");
    await app.wait(async () => (await app.driver.executeScript("return document.documentElement.dataset.theme")) === "light", 5000);
    await app.accessible("20-settings-light");
    await app.press("All items");
    await (await app.item("Cinema")).click();
    await app.find(By.xpath("//h1[text()='Cinema']"));
    await app.accessible("21-vault-light");
    await app.press("Edit");
    await app.find(By.xpath("//h1[text()='Edit item']"));
    await app.accessible("22-editor-light");
    await app.press("Cancel");

    await app.shortcut(",");
    await app.press("Look");
    await app.pick("Theme", "Dark");
    await app.choose("Text size", "150%");
    await (await app.input("Solid panels")).click();
    await app.press("All items");
    await (await app.item("Cinema")).click();
    for (const width of [1440, 900, 600]) {
      await app.resize(width, 760);
      await app.driver.sleep(300);
      await app.accessible(`23-large-text-${width}`);
      const wide = await app.driver.executeScript("return document.documentElement.scrollWidth - innerWidth");
      assert.ok(wide <= 0, `content is ${wide} px wider than a ${width} px window`);
    }
    await app.press("Folders");
    await app.find(By.css(".places"));
    await app.accessible("24-folders");
  });
});
