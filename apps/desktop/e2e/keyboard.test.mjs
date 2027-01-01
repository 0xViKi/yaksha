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
    await app.driver.wait(async () => (await focused(app)).startsWith("Search"), 5000);
    await app.keys(Key.ARROW_DOWN, Key.HOME);
    await app.find(By.xpath("//h1[text()='Bakery']"));
    await app.keys(Key.ARROW_DOWN);
    await app.find(By.xpath("//h1[text()='Cinema']"));
    await app.keys(Key.END);
    await app.find(By.xpath("//h1[text()='Dentist']"));
    await tabTo(app, "Copy password");
    await app.keys(Key.ENTER);
    await app.see("Password copied.");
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
    await app.driver.wait(async () => !(await app.driver.findElements(By.css("dialog"))).length, 5000);
    assert.equal(await focused(app), before);
  });

  await step("light theme, large text, solid panels and narrow windows", async () => {
    await app.shortcut(",");
    await app.press("Look and access");
    await app.choose("Theme", "Light");
    await app.driver.wait(async () => (await app.driver.executeScript("return document.documentElement.dataset.theme")) === "light", 5000);
    await app.accessible("20-settings-light");
    await app.press("Settings");
    await (await app.find(By.xpath("//*[@role='option'][contains(., 'Cinema')]"))).click();
    await app.find(By.xpath("//h1[text()='Cinema']"));
    await app.accessible("21-vault-light");
    await app.press("Edit");
    await app.find(By.xpath("//h1[text()='Edit item']"));
    await app.accessible("22-editor-light");
    await app.press("Cancel");

    await app.shortcut(",");
    await app.press("Look and access");
    await app.choose("Theme", "Dark");
    await app.choose("Text size", "150%");
    await (await app.input("Solid panels")).click();
    await app.press("Settings");
    await (await app.find(By.xpath("//*[@role='option'][contains(., 'Cinema')]"))).click();
    for (const width of [1440, 900, 600]) {
      await app.driver.manage().window().setRect({ x: 0, y: 0, width, height: 760 });
      await app.driver.sleep(300);
      await app.accessible(`23-large-text-${width}`);
      const wide = await app.driver.executeScript("return document.documentElement.scrollWidth - innerWidth");
      assert.ok(wide <= 0, `content is ${wide} px wider than a ${width} px window`);
    }
    await app.press("Menu");
    await app.accessible("24-menu");
  });
});
