// A pretend browser, the real bridge and the real app.
import assert from "node:assert/strict";
import { mkdir, readFile, writeFile } from "node:fs/promises";
import { join } from "node:path";
import { test } from "node:test";

import { PASSWORD, start, steps } from "./app.mjs";
import { PretendBrowser } from "./pretend-browser.mjs";

const PAGE = "https://example.test/login";
const state = (fits) => (event) => event.event === "state" && fits(event);

test("a browser gets one login at a time, and only after it is allowed", async (test) => {
  const app = await start(test, async (home) => {
    await mkdir(join(home, "config/google-chrome"), { recursive: true });
    await mkdir(join(home, "snap/firefox"), { recursive: true });
  });
  const step = steps(test);
  let browser, key, login;
  test.after(() => browser?.close());
  const manifest = join(app.home, "config/google-chrome/NativeMessagingHosts/io.github.0xviki.yaksha.json");

  await step("turning on a browser", async () => {
    await app.createVault();
    await app.invoke(`
      const draft = { id: null, revision: 0, item_type: "login", title: "Example", username: "robin", urls: ["example.test"],
        fields: [{ name: "password", value: "river-Anvil-60", concealed: true }, { name: "one-time code", value: "JBSWY3DPEHPK3PXP", concealed: true }],
        notes: "", favourite: false, folder: null, tags: [] };
      await call("save", { draft });
    `);
    await app.shortcut(",");
    await app.press("Browsers");
    await app.see("Nothing since you unlocked the vault.");
    await app.see("also here as a Flatpak or Snap");
    assert.throws(() => new PretendBrowser(app.env), /No browser is turned on/);
    await (await app.input("Chrome")).click();
    await app.wait(async () => JSON.parse(await readFile(manifest, "utf8").catch(() => "null")), 5000, "no file for Chrome");
    await app.accessible("browsers-1-on");
  });

  await step("the same number in both", async () => {
    browser = new PretendBrowser(app.env);
    await browser.event((event) => event.event === "app" && event.running);
    await browser.ask("hello", { key: null });
    assert.equal((await browser.event(state(() => true))).allowed, false);
    assert.equal((await browser.ask("logins", { url: PAGE })).refused, "not_allowed");
    const { code } = await browser.ask("connect", { name: "Chrome" });
    await app.see("Allow a browser?");
    await app.see(`${code.slice(0, 2)} ${code.slice(2)}`);
    await app.accessible("browsers-2-allow");
    await app.press("Don't allow");
    await browser.event((event) => event.event === "refused");
    await app.gone("Allow a browser?");
    assert.equal((await browser.ask("connect", { name: "Chrome" })).refused, "busy");
  });

  await step("allowing it", async () => {
    // Saying no keeps every browser quiet for half a minute. Starting again is faster than waiting.
    await app.quit();
    await browser.event((event) => event.event === "app" && !event.running);
    await app.open();
    await browser.event((event) => event.event === "app" && event.running);
    await browser.ask("hello", { key: null });
    // The question waits until the vault is open.
    await browser.ask("connect", { name: "Chrome" });
    await app.wait(async () => (await app.trayMenu())[0] === "Locked. A browser is waiting for you", 5000, "the tray does not say so");
    await app.unlock();
    await app.press("It's the same, allow");
    ({ key } = await browser.event((event) => event.event === "allowed"));
    const now = await browser.event(state((event) => event.allowed && event.open));
    await app.gone("Allow a browser?");
    await app.settled();
    assert.equal(now.look.accent, "fusion");
    assert.ok(now.locks_at > Date.now() / 1000);
  });

  await step("logins and codes for one address", async () => {
    const { logins } = await browser.ask("logins", { url: PAGE });
    assert.equal(logins.length, 1);
    assert.ok(logins[0].has_password && logins[0].has_code && !JSON.stringify(logins).includes("river"));
    login = logins[0].id;
    assert.deepEqual((await browser.ask("logins", { url: "https://example.test.evil.test/" })).logins, []);
    assert.equal((await browser.ask("login", { url: "https://evil.test/", login })).refused, "not_found");
    assert.deepEqual(await browser.ask("login", { url: PAGE, login }), { type: "login", username: "robin", password: "river-Anvil-60" });
    assert.match((await browser.ask("code", { url: PAGE, login, fill: true })).code, /^\d{6}$/);
    assert.equal((await browser.ask("copy_code", { url: PAGE, login })).clears_in, 10);
    assert.match(await app.clipboard(), /^\d{6}$/);
    await app.shortcut(",");
    await app.press("Browsers");
    await app.see("Connected now");
    await app.see("example.test, Chrome, just now");
    await app.accessible("browsers-3-used");
  });

  await step("locking from the browser", async () => {
    await browser.ask("lock");
    await app.see("Vault locked");
    await browser.event(state((event) => event.allowed && !event.open));
    assert.equal((await browser.ask("login", { url: PAGE, login })).refused, "locked");
  });

  await step("the key works later, and only until the browser is removed", async () => {
    await browser.close();
    browser = new PretendBrowser(app.env);
    await browser.event((event) => event.event === "app" && event.running);
    await browser.ask("hello", { key });
    await browser.event(state((event) => event.allowed));
    await app.unlock();
    await browser.event(state((event) => event.open));
    await app.settled();
    await app.shortcut(",");
    await app.press("Browsers");
    await app.press("Remove Chrome");
    await app.press("Remove");
    await browser.event(state((event) => !event.allowed));
    assert.equal((await browser.ask("logins", { url: PAGE })).refused, "not_allowed");
  });

  await step("wrong messages end only their own connection", async () => {
    browser.send("not a message");
    await browser.event((event) => event.event === "app" && !event.running);
    await browser.event((event) => event.event === "app" && event.running);
    assert.equal((await browser.ask("list")).refused, "invalid");
  });

  await step("turning it off", async () => {
    await (await app.input("Chrome")).click();
    await app.wait(async () => !(await readFile(manifest).catch(() => null)), 5000, "the file is still there");
    await browser.close();
  });
});

test("the browser brings Yaksha back", async (test) => {
  // Without an app, the bridge starts the one that ran last.
  const app = await start(test, async (home) => {
    await mkdir(join(home, ".mozilla/firefox"), { recursive: true });
  });
  await app.createVault();
  await app.invoke(`await call("set_browser", { id: "firefox", on: true })`);
  const browser = new PretendBrowser(app.env);
  test.after(() => browser.close());
  await browser.event((event) => event.event === "app" && event.running);
  await browser.ask("hello", { key: null });

  await app.press("Close Yaksha");
  await app.see("Yaksha keeps running");
  await app.pressToHide("Close the window");
  await app.wait(async () => !(await app.onScreen()), 5000, "the window is still there");
  assert.equal((await browser.ask("open")).type, "done");
  await app.wait(() => app.onScreen(), 5000, "the window did not come back");

  await app.quit();
  await browser.event((event) => event.event === "app" && !event.running);
  // A small stand-in, because the real one would not belong to this test's driver.
  const note = join(app.home, "started");
  const stand = join(app.home, "stand-in");
  await writeFile(stand, `#!/bin/sh\necho yes > "${note}"\n`, { mode: 0o755 });
  const file = join(app.home, "data/io.github.0xviki.yaksha/data/browser.json");
  await writeFile(file, JSON.stringify({ ...JSON.parse(await readFile(file, "utf8")), app: stand }));
  assert.equal((await browser.ask("open")).type, "done");
  for (let tries = 0; tries < 50 && !(await readFile(note).catch(() => null)); tries++) await new Promise((resolve) => setTimeout(resolve, 100));
  assert.equal(String(await readFile(note)), "yes\n");
  await app.open();
  await browser.event((event) => event.event === "app" && event.running);
});
