// Closing the window keeps Yaksha running, and the tray and a second start bring it back.
import assert from "node:assert/strict";
import { copyFile, mkdir, readdir, writeFile } from "node:fs/promises";
import { join } from "node:path";
import { test } from "node:test";

import { By, Key, start, steps } from "./app.mjs";

test("closing the window", async (t) => {
  const app = await start(t);
  const step = steps(t);
  await app.createVault();

  await step("the first time, Yaksha says that it keeps running", async () => {
    assert.ok(await app.onScreen());
    await app.press("Close Yaksha");
    await app.see("Yaksha keeps running");
    await app.accessible("72-keeps-running");
    assert.ok(await app.onScreen());
    await app.pressToHide("Close the window");
    await app.wait(async () => !(await app.onScreen()), 5000, "the window is still there");
    assert.ok(await app.onBus());
  });

  await step("starting it again brings back the open vault", async () => {
    await app.startAgain();
    await app.wait(() => app.onScreen(), 5000, "the window did not come back");
    await app.see("Unlocked");
  });

  await step("the tray menu leads to pages of the open vault", async () => {
    await app.pressToHide("Close Yaksha");
    await app.wait(async () => !(await app.onScreen()), 5000, "the window is still there");
    await app.chooseInTray("Password Generator");
    await app.wait(() => app.onScreen(), 5000, "the window did not come back");
    await app.find(By.xpath("//h1[.='Password generator']"));
    await app.chooseInTray("Settings");
    await app.find(By.css("nav[aria-label='Settings']"));
    await app.chooseInTray("Quick Search");
    await app.find(By.css("dialog.command-bar[open]"));
    await app.keys(Key.ESCAPE);
  });

  await step("the tray menu locks and opens", async () => {
    await app.pressToHide("Close Yaksha");
    await app.wait(async () => !(await app.onScreen()), 5000, "the window is still there");
    assert.deepEqual(await app.trayMenu(), ["Unlocked (off)", "Open Yaksha", "Lock Vault", "Quick Search", "Password Generator", "Settings", "Exit"]);
    await app.chooseInTray("Lock Vault");
    await app.see("Vault locked");
    assert.deepEqual(await app.trayMenu(), ["Locked (off)", "Open Yaksha", "Unlock Vault", "Quick Search (off)", "Password Generator", "Settings", "Exit"]);
    await app.chooseInTray("Unlock Vault");
    await app.wait(() => app.onScreen(), 5000, "the window did not come back");
    await app.wait(async () => (await app.size())[0] < 500, 5000, "it did not shrink");
    await app.picture("73-back-from-the-tray");
  });

  await step("a page chosen while the vault is locked opens after it", async () => {
    await app.chooseInTray("Password Generator");
    await app.see("Vault locked");
    await app.unlock();
    await app.find(By.xpath("//h1[.='Password generator']"));
  });

  await step("it can lock when the window closes", async () => {
    await app.settings("Security");
    await (await app.input("Lock when the window closes")).click();
    await app.accessible("74-settings-closing");
    await app.pressToHide("Close Yaksha");
    await app.see("Vault locked");
    assert.ok(!(await app.onScreen()));
    await app.startAgain();
    await app.wait(() => app.onScreen(), 5000, "the window did not come back");
  });

  await step("without the tray, closing ends Yaksha", async () => {
    await app.unlock();
    await app.settings("General");
    await (await app.input("Keep running when the window closes")).click();
    await app.settings("Security");
    await app.wait(async () => !(await app.driver.findElements(By.xpath("//label[contains(., 'Lock when the window closes')]"))).length, 5000, "the other choice is still there");
    await app.pressToHide("Close Yaksha");
    for (let tries = 0; tries < 100 && await app.onBus(); tries++) await new Promise((resolve) => setTimeout(resolve, 50));
    assert.ok(!(await app.onBus()));
  });
});

test("the tray warns about an older vault file", async (t) => {
  const app = await start(t);
  await app.createVault();
  const folder = join(app.home, "data/io.github.0xviki.yaksha/data/vaults");
  const file = join(folder, (await readdir(folder)).find((name) => name.endsWith(".yaksha")));
  await copyFile(file, join(app.home, "old"));
  await app.press("New item");
  await app.fill("Name", "Library");
  await app.press("Save");
  await app.see("Library");
  await app.chooseInTray("Lock Vault");
  await app.see("Vault locked");
  await copyFile(join(app.home, "old"), file);
  await app.unlock();
  await app.see("This vault file is older than expected");
  const says = (text) => app.wait(async () => (await app.trayMenu())[0] === text, 5000, `the tray does not say: ${text}`);
  await says("Unlocked. The vault file is older than expected");
  await app.press("Use it anyway");
  await says("Unlocked (off)");
});

test("a computer without the tray library", async (t) => {
  // Broken files are found before the real ones.
  const app = await start(t, async (home) => {
    const folder = join(home, "broken");
    await mkdir(folder);
    for (const name of ["ayatana-appindicator3", "appindicator3"]) {
      for (const end of ["so", "so.1"]) await writeFile(join(folder, `lib${name}.${end}`), "not a library");
    }
    return { LD_LIBRARY_PATH: folder };
  });
  await app.createVault();
  await assert.rejects(app.chooseInTray("Exit"), "there is a tray after all");
  await app.press("Close Yaksha");
  await app.pressToHide("Close the window");
  await app.wait(async () => !(await app.onScreen()), 5000, "the window is still there");
  await app.startAgain();
  await app.wait(() => app.onScreen(), 5000, "the window did not come back");
  await app.press("Lock now");
  await app.see("Vault locked");
  await app.driver.actions().keyDown(Key.CONTROL).sendKeys("q").perform().catch(() => {});
  for (let tries = 0; tries < 100 && await app.onBus(); tries++) await new Promise((resolve) => setTimeout(resolve, 50));
  assert.ok(!(await app.onBus()), "Ctrl+Q does not end it");
});
