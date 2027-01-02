// The generator's own window: a pretend browser asks for it, and gets a login only through the vault.
import assert from "node:assert/strict";
import { mkdir } from "node:fs/promises";
import { join } from "node:path";
import { test } from "node:test";

import { By, Key, PASSWORD, start, steps } from "./app.mjs";
import { PretendBrowser } from "./pretend-browser.mjs";

const PAGE = "https://trains.test/signup";

test("the generator for the browser", async (t) => {
  const app = await start(t, async (home) => {
    await mkdir(join(home, "config/google-chrome"), { recursive: true });
  });
  const step = steps(t);
  let browser;
  t.after(() => browser?.close());
  const text = () => app.driver.executeScript("return document.querySelector('output')?.textContent ?? ''");
  const windows = () => app.driver.getAllWindowHandles();
  const ask = (url, username = "") => browser.ask("generate", { url, username });

  await app.createVault();
  await app.invoke(`await call("set_browser", { id: "chrome", on: true })`);
  browser = new PretendBrowser(app.env);
  await browser.event((event) => event.event === "app" && event.running);
  await browser.ask("hello", { key: null });
  await browser.ask("connect", { name: "Chrome" });
  await app.press("It's the same, allow");
  await browser.event((event) => event.event === "allowed");

  await step("a password is saved first, and then the browser may fill it", async () => {
    assert.equal((await ask(PAGE, "mara")).type, "done");
    await app.toGenerator();
    await app.see("New password for trains.test");
    await app.wait(async () => (await text()).length === 20, 5000, "no password");
    await app.accessible("80-quick");
    await app.pick("Kind", "Passphrase");
    await app.wait(async () => (await text()).split("-").length >= 6, 5000, "no passphrase");
    await app.accessible("81-quick-words");
    const made = await text();
    await app.pressToHide("Save and fill");
    const { url, login } = await browser.event((event) => event.event === "made");
    assert.equal(url, PAGE);
    assert.deepEqual(await browser.ask("login", { url: PAGE, login }), { type: "login", username: "mara", password: made });
    await app.toMain();
    await app.press("All items");
    await app.item("trains.test");
  });

  await step("it is gone ten seconds after the last key, and never on the clipboard", async () => {
    await ask(PAGE);
    await app.toGenerator();
    await app.wait(async () => (await text()).length === 20, 5000, "no password");
    await app.driver.sleep(6000);
    const made = await text();
    await app.fill("Username", "robin");
    await app.driver.sleep(6000);
    assert.equal(await text(), made, "a key starts the seconds again");
    await app.driver.executeScript("getSelection().selectAllChildren(document.querySelector('output'))");
    await app.driver.actions().keyDown(Key.CONTROL).sendKeys("c").keyUp(Key.CONTROL).perform();
    assert.equal(await app.clipboard(), "");
    await app.see("Cleared after 10 seconds.");
    assert.equal(await text(), "");
    assert.ok(!(await app.driver.getPageSource()).includes(made));
    assert.ok(!(await (await app.find(By.css("button[type=submit]"))).isEnabled()));
    await app.accessible("82-quick-cleared");
    await app.press("Make a new one");
    await app.wait(async () => (await text()).length === 20 && (await text()) !== made, 5000, "no new one");
    assert.ok(!(await app.driver.findElements(By.xpath("//button[normalize-space(.)='Copy']"))).length);
  });

  await step("without a website it goes into the vault, under a name", async () => {
    await ask(null);
    await app.see("New password");
    await app.wait(async () => (await text()).length === 20, 5000, "no password");
    await app.fill("Name", "Home router");
    await app.pressToHide("Save in the vault");
    await app.toMain();
    await app.item("Home router");
  });

  await step("a locked vault asks for the master password there first", async () => {
    await app.press("Lock now");
    await app.see("Vault locked");
    assert.equal((await ask(PAGE, "ada")).type, "done");
    await app.toGenerator();
    await app.see("Unlock it to make a new password for your browser.");
    assert.ok(!(await app.driver.getPageSource()).includes("trains.test"));
    await app.accessible("83-quick-locked");
    await app.unlock();
    await app.see("New password for trains.test");
    await app.toMain(false);
    await app.settled();
    await app.toGenerator();
    await app.pressToHide("Close");
    await app.toMain();
  });

  await step("locking closes it", async () => {
    await ask(PAGE);
    await app.toGenerator();
    await app.wait(async () => (await text()).length === 20, 5000, "no password");
    await browser.ask("lock");
    await app.toMain();
    await app.see("Vault locked");
    await app.unlock();
    await app.settled();
    assert.equal((await windows()).length, 1);
  });
});

test("outside of a driver, each window starts again with a process of its own", async (t) => {
  const app = await start(t, async (home) => {
    await mkdir(join(home, "config/google-chrome"), { recursive: true });
  });
  await app.createVault();
  await app.invoke(`await call("set_browser", { id: "chrome", on: true })`);
  const browser = new PretendBrowser(app.env);
  t.after(() => browser.close());
  await browser.event((event) => event.event === "app" && event.running);
  await browser.ask("hello", { key: null });
  await browser.ask("connect", { name: "Chrome" });
  await app.press("It's the same, allow");
  const { key } = await browser.event((event) => event.event === "allowed");
  await app.quit();
  await browser.event((event) => event.event === "app" && !event.running);

  const user = await app.openAsUser();
  await browser.event((event) => event.event === "app" && event.running);
  await browser.ask("hello", { key });
  const generator = () => user.xdotool("search", "--onlyvisible", "--name", "^Yaksha generator$").catch(() => "");
  await browser.ask("generate", { url: PAGE, username: "" });
  // It has its final size once the page is there.
  const fitted = async () => await generator() && (await user.size(await generator()))[0] < 480;
  await user.wait("the generator's window", fitted);
  const [small] = await user.size();
  await user.xdotool("windowfocus", await generator());
  await user.xdotool("type", "--delay", "20", PASSWORD);
  assert.notDeepEqual(await user.copies(PASSWORD), [], "nothing was typed");
  await user.key("Return");
  await user.wait("the open vault", async () => (await user.size())[0] > small + 200);
  assert.ok(await generator(), "its window is gone");
  await user.forgets(PASSWORD);
  await user.xdotool("windowfocus", await generator());
  await user.key("Escape");
  await user.wait("the generator to close", async () => !(await generator()));
  await browser.ask("generate", { url: PAGE, username: "" });
  await user.wait("the generator's window again", generator);
  await browser.ask("lock");
  await user.wait("the generator to close", async () => !(await generator()));
});
