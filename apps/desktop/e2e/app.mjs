// Starts the real app on its own screen, message bus and home folder, and drives it as a user would.
// Linux only: it needs WebKitWebDriver, Xvfb, dbus-run-session and xclip.
import assert from "node:assert/strict";
import { execFile, spawn } from "node:child_process";
import { mkdtemp, mkdir, rm, writeFile } from "node:fs/promises";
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

export const PASSWORD = "made up words for tests";
export { By, Key };

const freePort = () =>
  new Promise((resolve) => {
    const server = createServer().listen(0, "127.0.0.1", () => {
      const { port } = server.address();
      server.close(() => resolve(port));
    });
  });

export async function start(test, { size = [1440, 900] } = {}) {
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
  };
  // The bus address is written down, so that a test can send a message on the same bus.
  const server = spawn("dbus-run-session", [
    "--", "sh", "-c", 'echo "$DBUS_SESSION_BUS_ADDRESS"; exec WebKitWebDriver --port="$0" >&2', String(port),
  ], { env, detached: true, stdio: ["ignore", "pipe", "ignore"] });
  const bus = String(await new Promise((resolve) => server.stdout.once("data", resolve))).trim();
  const app = new App(home, { ...env, DBUS_SESSION_BUS_ADDRESS: bus }, port, size);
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

class App {
  constructor(home, env, port, size) {
    Object.assign(this, { home, env, port, size });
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
    const [width, height] = this.size;
    await this.driver.manage().window().setRect({ x: 0, y: 0, width, height });
  }

  async quit() {
    await this.driver?.quit().catch(() => {});
    this.driver = null;
  }

  /** Waits, and on failure says what the page shows. Everything in it is made up. */
  async wait(condition, time = WAIT, message = "") {
    try {
      return await this.driver.wait(condition, time, message);
    } catch (cause) {
      await this.picture(`failed-${Date.now()}`);
      const page = await this.driver.executeScript("return document.body.innerText").catch(String);
      throw new Error(`${cause.message}\nThe page shows:\n${page.replace(/\n+/g, "\n").slice(0, 1500)}`, { cause });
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
    const button = `button[normalize-space(.)=${quote(name)} or @aria-label=${quote(name)} or starts-with(@aria-label, ${quote(`${name} (`)})]`;
    const locator = By.xpath(`//dialog[@open]//${button} | //body[not(.//dialog[@open])]//${button}`);
    await this.wait(async () => {
      for (const element of await this.driver.findElements(locator)) {
        try {
          if (!(await element.isDisplayed()) || !(await element.isEnabled())) continue;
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
    const select = await this.input(label);
    await select.findElement(By.xpath(`option[normalize-space(.)=${quote(option)}]`)).click();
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

  /** What a desktop sends when the user locks the screen. */
  lockScreen() {
    return run("dbus-send", [
      "--session", "--type=signal", "/org/freedesktop/ScreenSaver", "org.freedesktop.ScreenSaver.ActiveChanged", "boolean:true",
    ], { env: this.env });
  }

  async picture(name) {
    if (!PICTURES) return;
    await mkdir(PICTURES, { recursive: true });
    await writeFile(join(PICTURES, `${name}.png`), await this.driver.takeScreenshot(), "base64");
  }

  /** Checks this screen against the WCAG 2.2 AA rules that a program can check. */
  async accessible(name) {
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
    await this.press("Next: recovery key");
    return this.confirmKey();
  }

  async confirmKey() {
    await this.find(By.css(".key-groups li"));
    const key = (await this.driver.executeScript(
      "return [...document.querySelectorAll('.scene .key-groups li')].map((li) => li.textContent)",
    )).join("-");
    await this.press("I have it");
    await this.fill("Recovery key", key);
    await this.press("Finish");
    await this.see("Vault unlocked");
    return key;
  }

  async unlock(password = PASSWORD) {
    await this.fill("Master password", password);
    await this.press("Unlock");
  }
}

function quote(text) {
  return text.includes('"') ? `'${text}'` : `"${text}"`;
}
