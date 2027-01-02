// Starts the real app on its own screen, message bus and home folder, and drives it as a user would.
// Linux only: it needs WebKitWebDriver, Xvfb, dbus-run-session, xclip, xdotool and openbox.
import assert from "node:assert/strict";
import { execFile, spawn } from "node:child_process";
import { mkdtemp, mkdir, open, readdir, readFile, rm, writeFile } from "node:fs/promises";
import { createServer } from "node:net";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { promisify } from "node:util";

import axe from "axe-core";
import { By, Capabilities, error, Key, until, WebDriver } from "selenium-webdriver";
import { Executor, HttpClient } from "selenium-webdriver/http/index.js";

const run = promisify(execFile);
const BINARY = process.env.YAKSHA_APP ?? join(import.meta.dirname, "../src-tauri/target/debug/yaksha-desktop");
/** Set it to keep pictures of each screen. */
const PICTURES = process.env.PICTURES;
const WAIT = 20_000;
/** Where the tray library puts the menu, by the name of the icon. */
const TRAY_MENU = "/org/ayatana/NotificationItem/tray_icon_tray_app_yaksha/Menu";

export const PASSWORD = "made up words for tests";
export { By, error, Key };

const freePort = () =>
  new Promise((resolve) => {
    const server = createServer().listen(0, "127.0.0.1", () => {
      const { port } = server.address();
      server.close(() => resolve(port));
    });
  });

/** `more` adds to the variables that the app starts with. */
export async function start(test, more = () => ({})) {
  const home = await mkdtemp(join(tmpdir(), "yaksha-e2e-"));
  const screen = spawn("Xvfb", ["-displayfd", "3", "-screen", "0", "1600x1000x24", "-nolisten", "tcp"], {
    stdio: ["ignore", "ignore", "ignore", "pipe"],
  });
  const display = `:${String(await new Promise((resolve) => screen.stdio[3].once("data", resolve))).trim()}`;
  const port = await freePort();
  const env = {
    ...process.env,
    DISPLAY: display,
    HOME: home,
    XDG_DATA_HOME: join(home, "data"),
    XDG_CONFIG_HOME: join(home, "config"),
    XDG_CACHE_HOME: join(home, "cache"),
    // Numbers and dates look the same on every computer.
    LANG: "en_US.UTF-8",
    LC_ALL: "en_US.UTF-8",
    GDK_BACKEND: "x11",
    TAURI_AUTOMATION: "true",
    TAURI_WEBVIEW_AUTOMATION: "true",
    ...await more(home),
  };
  // The bus address is written down, so that a test can send a message on the same bus.
  const server = spawn("dbus-run-session", [
    "--", "sh", "-c", 'echo "$DBUS_SESSION_BUS_ADDRESS"; exec WebKitWebDriver --port="$0" >&2', String(port),
  ], { env, detached: true, stdio: ["ignore", "pipe", "ignore"] });
  const bus = String(await new Promise((resolve) => server.stdout.once("data", resolve))).trim();
  const app = new App(home, { ...env, DBUS_SESSION_BUS_ADDRESS: bus }, port);
  test.after(async () => {
    await app.quit();
    process.kill(-server.pid);
    screen.kill();
    await rm(home, { recursive: true, force: true, maxRetries: 5, retryDelay: 200 });
  });
  await app.open();
  return app;
}

/** Parts of one story. When a part fails, the ones after it can't work, so they are skipped. */
export function steps(test) {
  let failed = false;
  return (name, run) => test.test(name, { skip: failed }, async () => {
    try {
      await run();
    } catch (error) {
      failed = true;
      throw error;
    }
  });
}

/** The app on the same screen, used only from outside. */
class User {
  constructor(env, home) {
    Object.assign(this, { env, home, app: spawn(BINARY, [], { env, stdio: "ignore" }) });
  }

  async xdotool(...args) {
    return (await run("xdotool", args, { env: this.env })).stdout.trim();
  }

  async window() {
    return (await this.xdotool("search", "--onlyvisible", "--name", "^Yaksha$").catch(() => "")).split("\n").at(-1);
  }

  async wait(what, condition, time = WAIT) {
    const end = Date.now() + time;
    while (!(await condition())) {
      assert.ok(Date.now() < end, `waited too long for ${what}`);
      await new Promise((resolve) => setTimeout(resolve, 100));
    }
    // The page needs a moment to draw itself and to put the cursor into its field.
    await new Promise((resolve) => setTimeout(resolve, 700));
  }

  async size(window) {
    const text = await this.xdotool("getwindowgeometry", "--shell", window ?? await this.window());
    return ["WIDTH", "HEIGHT"].map((name) => Number(new RegExp(`${name}=(\\d+)`).exec(text)[1]));
  }

  async type(text) {
    await this.xdotool("windowfocus", await this.window());
    await this.xdotool("type", "--delay", "20", text);
  }

  key(name) {
    return this.xdotool("key", name);
  }

  /** Fails if a text stays in memory. What is given back can take a moment to go. */
  async forgets(text) {
    let left = [];
    for (let tries = 0; tries < 20; tries++) {
      left = await this.copies(text);
      if (!left.length) return;
      await new Promise((resolve) => setTimeout(resolve, 500));
    }
    assert.fail(`still in memory:\n${left.join("\n")}`);
  }

  /**
   * Where a text is in the memory of the app and of the web engine's processes: the process, and what is around it.
   * The driver typed the password to create the vault and still runs, but it is a tool of these tests.
   */
  async copies(text) {
    const found = [];
    for (const pid of (await readdir("/proc")).filter((name) => /^\d+$/.test(name))) {
      const ours = await readFile(`/proc/${pid}/environ`, "utf8").catch(() => "");
      const command = await readFile(`/proc/${pid}/comm`, "utf8").catch(() => "");
      if (!ours.split("\0").includes(`HOME=${this.home}`) || !/^(yaksha|WebKit(?!WebDriver))/.test(command)) continue;
      const memory = await open(`/proc/${pid}/mem`).catch(() => null);
      if (!memory) continue;
      const pages = await open(`/proc/${pid}/pagemap`);
      for (const [, from, to] of (await readFile(`/proc/${pid}/maps`, "utf8")).matchAll(/^(\w+)-(\w+) rw/gm)) {
        for await (const part of used(pages, parseInt(from, 16), parseInt(to, 16))) found.push(...(await around(memory, ...part, text)).map((near) => `${command.trim()}: ${near}`));
      }
      await pages.close();
      await memory.close();
    }
    return found;
  }
}

const PAGE = 4096;

/** The parts that hold something. The web engine reserves far more than it uses, which takes too long to read. */
async function* used(pages, from, to) {
  const ENTRY = 8;
  const block = Buffer.alloc(1 << 20);
  let start = null;
  for (let at = from; at < to;) {
    const wanted = Math.min(block.length, ((to - at) / PAGE) * ENTRY);
    const { bytesRead } = await pages.read(block, 0, wanted, (at / PAGE) * ENTRY);
    if (!bytesRead) break;
    for (let i = ENTRY - 1; i < bytesRead; i += ENTRY, at += PAGE) {
      // The two highest bits say that a page is in memory or swapped out.
      if (block[i] & 0xc0) start ??= at;
      else if (start !== null) {
        yield [start, at];
        start = null;
      }
    }
  }
  if (start !== null) yield [start, to];
}

/** What is around a text in a part of a process's memory, in one or two bytes for each letter. */
async function around(memory, from, to, text) {
  const block = Buffer.alloc(to - from);
  const { bytesRead } = await memory.read(block, 0, block.length, from).catch(() => ({ bytesRead: 0 }));
  const found = [];
  for (const wanted of [Buffer.from(text), Buffer.from(text, "utf16le")]) {
    for (let i = block.indexOf(wanted); i >= 0 && i < bytesRead; i = block.indexOf(wanted, i + 1)) {
      found.push(block.toString("latin1", Math.max(0, i - 80), i + wanted.length + 80).replace(/[^ -~]+/g, "·"));
    }
  }
  return found;
}

class App {
  constructor(home, env, port) {
    Object.assign(this, { home, env, port });
  }

  async open() {
    for (let tries = 0; ; tries++) {
      try {
        const server = new Executor(new HttpClient(`http://127.0.0.1:${this.port}`));
        const wanted = new Capabilities({ "webkitgtk:browserOptions": { binary: BINARY } });
        this.driver = WebDriver.createSession(server, wanted);
        await this.driver.getSession();
        break;
      } catch (cause) {
        if (tries === 20) throw cause;
        await new Promise((resolve) => setTimeout(resolve, 250));
      }
    }
  }

  async quit() {
    this.user?.app.kill();
    this.user = null;
    await this.driver?.quit().catch(() => {});
    this.driver = null;
    // While the old app still closes, a new one would only hand over to it and end.
    for (let tries = 0; tries < 100 && await this.onBus(); tries++) await new Promise((resolve) => setTimeout(resolve, 50));
  }

  async onBus() {
    const { stdout } = await run("dbus-send", [
      "--session", "--print-reply", "--dest=org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus.ListNames",
    ], { env: this.env });
    return stdout.includes("yaksha");
  }

  /** Waits, and on failure says what the page shows. Everything in it is made up. */
  async wait(condition, time = WAIT, message = "") {
    // The page may redraw while the driver looks at it. That only means: not yet.
    // Locking also loads it again, and what the driver was just looking for goes with the old page.
    const look = async () => {
      try {
        return await (typeof condition === "function" ? condition() : condition.fn(this.driver));
      } catch (cause) {
        if (cause instanceof error.StaleElementReferenceError || cause instanceof error.NoSuchFrameError) return false;
        throw cause;
      }
    };
    try {
      return await this.driver.wait(look, time, message);
    } catch (cause) {
      await this.picture(`failed-${Date.now()}`);
      const page = await this.driver.executeScript("return document.body.innerText").catch(String);
      throw new Error(`${cause.name}: ${cause.message}\nThe page shows:\n${page.replace(/\n+/g, "\n").slice(0, 1500)}`, { cause });
    }
  }

  find(locator) {
    return this.wait(until.elementLocated(locator), WAIT, `waiting for ${locator}`);
  }

  async see(text) {
    await this.find(By.xpath(`//*[text()[contains(normalize-space(.), ${quote(text)})]]`));
  }

  async gone(text) {
    const locator = By.xpath(`//*[text()[contains(normalize-space(.), ${quote(text)})]]`);
    await this.wait(async () => !(await this.driver.findElements(locator)).length, WAIT, `still there: ${text}`);
  }

  /** Presses a button by the name a screen reader gives it. In an open dialog, only there. */
  async press(name) {
    const button = `button[normalize-space(.)=${quote(name)} or *[self::small or self::span[@class="name"]][normalize-space(.)=${quote(name)}] or @aria-label=${quote(name)} or starts-with(@aria-label, ${quote(`${name} (`)})]`;
    const locator = By.xpath(`//dialog[@open]//${button} | //body[not(.//dialog[@open])]//${button}`);
    await this.wait(async () => {
      for (const element of await this.driver.findElements(locator)) {
        try {
          if (!(await element.isDisplayed()) || !(await element.isEnabled())) continue;
          // WebKit's driver does not scroll to a button whose edge is already in the window.
          await this.driver.executeScript("arguments[0].scrollIntoView({ block: 'nearest' })", element);
          await this.still(element);
          await element.click();
          return true;
        } catch (cause) {
          // The page changed in between, for example because a dialog closed.
          if (!(cause instanceof error.ElementClickInterceptedError || cause instanceof error.StaleElementReferenceError)) throw cause;
        }
      }
      return false;
    }, WAIT, `no button to press: ${name}`);
  }

  /** Waits until an element stops moving. The window changes its size between screens. */
  still(element) {
    return this.driver.executeAsyncScript(`
      const [element, done] = arguments;
      let before = "", same = 0;
      const look = () => {
        const { x, y } = element.getBoundingClientRect();
        const now = [x, y, innerWidth, innerHeight].join();
        same = now === before ? same + 1 : 0;
        before = now;
        if (same < 4) requestAnimationFrame(look); else done();
      };
      look();
    `, element);
  }

  /** Unfolds "More choices". After locking, the window is still getting smaller, and a click would miss. */
  async more() {
    const summary = await this.find(By.css(".more summary"));
    await this.still(summary);
    await summary.click();
  }

  async input(label) {
    const dialog = (await this.driver.findElements(By.css("dialog[open]"))).length ? "//dialog[@open]" : "";
    const found = await this.find(By.xpath(`${dialog}//label[normalize-space(.)=${quote(label)}]`));
    const id = await found.getAttribute("for");
    return id ? this.driver.findElement(By.id(id)) : found.findElement(By.css("input"));
  }

  async fill(label, text) {
    const input = await this.input(label);
    await this.driver.executeScript("arguments[0].focus(); arguments[0].select()", input);
    await input.sendKeys(Key.BACK_SPACE, text);
    return input;
  }

  async choose(label, option) {
    await (await this.input(label)).click();
    await (await this.find(By.xpath(`//*[@role='listbox']//*[@role='option'][normalize-space(.)=${quote(option)}]`))).click();
  }

  /** Opens the settings at one of their sections. */
  async settings(section) {
    await this.press("Settings");
    await (await this.find(By.xpath(`//nav[@aria-label='Settings']//button[normalize-space(.)=${quote(section)}]`))).click();
    await this.find(By.xpath(`//main//h1[normalize-space(.)=${quote(section)}]`));
  }

  /** Chooses one of a few that are all in view. */
  async pick(label, option) {
    await (await this.find(By.xpath(`//fieldset[legend[normalize-space(.)=${quote(label)}]]//label[normalize-space(.)=${quote(option)}]`))).click();
  }

  keys(...keys) {
    return this.driver.actions().sendKeys(...keys).perform();
  }

  shortcut(key) {
    return this.driver.actions().keyDown(Key.CONTROL).sendKeys(key).keyUp(Key.CONTROL).perform();
  }

  /** Calls the Rust side directly. Only to prepare data, never to check a screen. */
  async invoke(script, ...args) {
    const result = await this.driver.executeAsyncScript(`
      const done = arguments[arguments.length - 1];
      const call = window.__TAURI_INTERNALS__.invoke;
      (async (...args) => { ${script} })(...arguments)
        .then((value) => done({ value }), (error) => done({ error: JSON.stringify(error) }));
    `, ...args);
    assert.equal(result.error, undefined);
    return result.value;
  }

  async clipboard() {
    try {
      const { stdout } = await run("timeout", ["2", "xclip", "-selection", "clipboard", "-o"], { env: this.env });
      return stdout;
    } catch {
      return "";
    }
  }

  /** Types a path into the system's file picker, whose window has this title. */
  async answer(title, path) {
    const xdotool = async (...args) => (await run("xdotool", args, { env: this.env })).stdout.trim();
    const id = (await xdotool("search", "--sync", "--onlyvisible", "--name", title)).split("\n")[0];
    await xdotool("windowfocus", "--sync", id);
    await new Promise((resolve) => setTimeout(resolve, 500));
    if (path) {
      // The first stroke opens the field for the path, which can miss the ones right after it.
      await xdotool("type", "/");
      await new Promise((resolve) => setTimeout(resolve, 500));
      await xdotool("key", "ctrl+a");
      await xdotool("type", "--delay", "15", path);
      await new Promise((resolve) => setTimeout(resolve, 500));
    }
    await xdotool("key", path ? "Return" : "Escape");
    await this.wait(async () => !(await xdotool("search", "--onlyvisible", "--name", title).catch(() => "")), 5000, `the picker is still open: ${title}`);
  }

  /** Whether the window shows, also to somebody who looks for it from outside. */
  async onScreen() {
    const { stdout } = await run("xdotool", ["search", "--onlyvisible", "--name", "^Yaksha$"], { env: this.env }).catch(() => ({ stdout: "" }));
    return !!stdout.trim();
  }

  /** Presses a button that hides the window. The driver would wait for a hidden page to draw itself. */
  async pressToHide(name) {
    const button = await this.find(By.xpath(`//button[normalize-space(.)=${quote(name)} or @aria-label=${quote(name)}]`));
    await this.driver.executeScript("setTimeout(() => arguments[0].click(), 50)", button);
  }

  /** What happens when the user starts Yaksha from the menu while it runs. */
  async startAgain() {
    await run(BINARY, [], { env: this.env, timeout: 10_000 });
  }

  /** The tray menu, as a desktop's panel reads it over the message bus. Gives back how to ask it, and its layout. */
  async tray() {
    const gdbus = async (...args) => (await run("gdbus", ["call", "--session", ...args], { env: this.env })).stdout;
    const names = await gdbus("--dest", "org.freedesktop.DBus", "--object-path", "/org/freedesktop/DBus", "--method", "org.freedesktop.DBus.ListNames");
    // Only one of them has the menu, and some never answer.
    return Promise.any([...names.matchAll(/'(:[\d.]+)'/g)].map(async ([, dest]) => {
      const ask = (method, ...args) => gdbus("--timeout", "3", "--dest", dest, "--object-path", TRAY_MENU, "--method", `com.canonical.dbusmenu.${method}`, ...args);
      const layout = await ask("GetLayout", "--", "0", "-1", "[]");
      const entries = [...layout.matchAll(/\((\d+), (\{[^}]*'label': <'([^']*)'>[^}]*\})/g)]
        .map(([, id, all, name]) => ({ id, name, on: !all.includes("'enabled': <false>") }));
      if (!entries.length) throw new Error(layout);
      return { ask, entries };
    }));
  }

  /** What the tray menu offers, from top to bottom. */
  async trayMenu() {
    return (await this.tray()).entries.map(({ name, on }) => on ? name : `${name} (off)`);
  }

  async chooseInTray(name) {
    const { ask, entries } = await this.tray();
    const entry = entries.find((entry) => entry.name === name);
    assert.ok(entry?.on, `can't choose ${name}`);
    await ask("Event", entry.id, "clicked", "<0>", "0");
  }

  /** What a desktop sends when the user locks the screen. */
  lockScreen() {
    return run("dbus-send", [
      "--session", "--type=signal", "/org/freedesktop/ScreenSaver", "org.freedesktop.ScreenSaver.ActiveChanged", "boolean:true",
    ], { env: this.env });
  }

  /** Starts the app without the driver. `quit` comes first. */
  async openAsUser() {
    const { TAURI_AUTOMATION: _, TAURI_WEBVIEW_AUTOMATION: __, ...env } = this.env;
    const user = new User(env, this.home);
    this.user = user;
    await user.wait("a window", () => user.window());
    return user;
  }

  /** Starts a window manager, as every desktop has, and gives back what ends it. */
  async manageWindows() {
    const manager = spawn("openbox", ["--sm-disable"], { env: this.env, stdio: "ignore" });
    await this.wait(async () => (await run("xdotool", ["get_num_desktops"], { env: this.env }).catch(() => null))?.stdout.trim(), 5000, "no window manager");
    return () => manager.kill();
  }

  /** Holds the window at a point of the page and moves the mouse. Gives back how far the window went. */
  async drag([x, y], [right, down]) {
    const xdotool = async (...args) => (await run("xdotool", args, { env: this.env })).stdout.trim();
    const id = (await xdotool("search", "--onlyvisible", "--name", "^Yaksha$")).split("\n").at(-1);
    const place = async () => Object.fromEntries((await xdotool("getwindowgeometry", "--shell", id)).split("\n").map((line) => line.split("=")));
    const pause = () => new Promise((resolve) => setTimeout(resolve, 150));
    const before = await place();
    await xdotool("mousemove", "--window", id, String(Math.round(x)), String(Math.round(y)));
    await xdotool("mousedown", "1");
    await pause();
    for (const part of [0.25, 0.5, 0.75, 1]) {
      await xdotool("mousemove", String(Math.round(Number(before.X) + x + right * part)), String(Math.round(Number(before.Y) + y + down * part)));
      await pause();
    }
    await xdotool("mouseup", "1");
    await pause();
    const after = await place();
    return [after.X - before.X, after.Y - before.Y];
  }

  /** The size of the page, which is the size of the window. */
  async size() {
    return this.driver.executeScript("return [innerWidth, innerHeight]");
  }

  async resize(width, height) {
    await this.driver.manage().window().setRect({ x: 0, y: 0, width, height });
    await this.wait(async () => (await this.size())[0] === width, 5000, `the window did not become ${width} wide`);
  }

  /** Changes settings without the screens, to prepare a test. The vault has to open again to show some of them. */
  async prefer(change) {
    await this.invoke(`
      const { preferences } = await call("status");
      await call("update_preferences", { preferences: { ...preferences, ...args[0] } });
    `, change);
    await this.press("Lock now");
    await this.see("Vault locked");
    await this.unlock();
    await this.settled();
  }

  /** Goes to the generator's own window once it is there. */
  async toGenerator() {
    this.main ??= await this.driver.getWindowHandle();
    const other = async () => (await this.driver.getAllWindowHandles()).find((window) => window !== this.main);
    await this.wait(other, 8000, "no window for the generator");
    await this.driver.switchTo().window(await other());
  }

  /** Back to the app's window. With `gone`, once the other one is closed. */
  async toMain(gone = true) {
    if (gone) await this.driver.wait(async () => (await this.driver.getAllWindowHandles()).length === 1, 8000, "the generator's window is still there");
    await this.driver.switchTo().window(this.main);
  }

  /** The panels have arrived, and nothing moves any more. */
  async settled() {
    await this.find(By.css(".vault:not(.arriving)"));
  }

  /** The button that opens an item. */
  item(title) {
    return this.find(By.xpath(`//*[@data-id]//button[contains(@class, 'open')][.//*[text()=${quote(title)}]]`));
  }

  async picture(name) {
    if (!PICTURES) return;
    await mkdir(PICTURES, { recursive: true });
    // The first picture after a change can still show the page before it.
    await this.driver.takeScreenshot();
    await writeFile(join(PICTURES, `${name}.png`), await this.driver.takeScreenshot(), "base64");
  }

  /** Checks this screen against the WCAG 2.2 AA rules that a program can check. */
  async accessible(name) {
    if (PICTURES) await this.driver.sleep(500);
    await this.picture(name);
    const found = await this.driver.executeAsyncScript(`
      const done = arguments[arguments.length - 1];
      if (!window.axe) { ${axe.source} }
      axe.run({ runOnly: ["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa", "best-practice"] })
        .then(({ violations }) => done(violations.map(({ id, nodes }) =>
          id + ": " + nodes.slice(0, 3).map((node) => node.html.slice(0, 160) + " " + node.failureSummary).join(" | "))));
    `);
    assert.deepEqual(found, [], name);
  }

  /** Creates a vault through the screens, and returns its recovery key. */
  async createVault(password = PASSWORD) {
    await this.fill("Master password", password);
    await this.fill("Type it again", password);
    await this.press("Next: vault");
    await this.press("Next: backups");
    await this.press("Next: recovery key");
    const key = await this.confirmKey();
    await this.openNewVault();
    return key;
  }

  async confirmKey() {
    await this.find(By.css(".key-groups li"));
    const key = (await this.driver.executeScript(
      "return [...document.querySelectorAll('.scene .key-groups li')].map((li) => li.textContent)",
    )).join("-");
    await this.press("I have it");
    await this.fill("Recovery key", key);
    await this.press("Finish");
    return key;
  }

  /** The last step of setup. */
  async openNewVault() {
    await this.press("Open the vault");
    await this.settled();
  }

  async unlock(password = PASSWORD) {
    await this.fill("Master password", password);
    await this.press("Unlock");
  }
}

function quote(text) {
  return text.includes('"') ? `'${text}'` : `"${text}"`;
}
