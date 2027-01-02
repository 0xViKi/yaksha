// The real extension in Chromium, with the real bridge and the real app. Websites are made up here.
import assert from "node:assert/strict";
import { mkdir, writeFile } from "node:fs/promises";
import { join } from "node:path";
import { test } from "node:test";

import { start, steps } from "../../desktop/e2e/app.mjs";
import { withExtension } from "./browser.mjs";
import { QR } from "./qr.mjs";

const PICTURES = process.env.PICTURES;
const KEY = "JBSWY3DPEHPK3PXP";
const WAIT = 8000;

const page = (body, head = "") => `<!doctype html><html lang="en"><title>Tidewater Library</title><meta name="viewport" content="width=device-width">${head}
<style>body{margin:0;font:16px system-ui;background:linear-gradient(120deg,#b4472f,#e0a23c 40%,#2f6f73 70%,#7d2f4f);min-height:100vh}form{display:grid;gap:12px;width:320px;margin:0 auto;padding:24px;background:#f5f1e8;border-radius:8px;translate:0 130px}input{font:inherit;padding:8px}</style>${body}`;
const LOGIN = '<form action="/home"><h1>Sign in</h1><input name="user" aria-label="Username"><input name="pass" type="password" aria-label="Password"><button>Sign in</button></form>';
const STEALS = (how) => page(`${LOGIN}<script>${how}</script>`);

const SITES = {
  "/login": page(LOGIN),
  "/home": page("<h1>Welcome</h1>"),
  "/first": page('<form action="/second"><h1>Sign in</h1><input name="email" type="email"><button>Next</button></form>'),
  "/second": page('<form action="/code"><input name="pass" type="password"><button>Sign in</button></form>'),
  "/code": page('<form action="/home"><label>Verification code <input name="code" maxlength="6"></label><button>Go</button></form>'),
  "/boxes": page(`<form>${Array.from({ length: 6 }, (_, i) => `<input name="d${i}" maxlength="1" size="1">`).join("")}</form>
    <script>const all=[...document.querySelectorAll("input")];all.forEach((field,i)=>field.oninput=()=>field.value&&all[i+1]?.focus())</script>`),
  "/react": page(`${LOGIN}<script>
    // What React does: it notices a new value only if the field itself was written to, not its own copy.
    for (const field of document.querySelectorAll("input")) {
      const real = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value");
      let known = "";
      Object.defineProperty(field, "value", { get: () => real.get.call(field), set: (value) => { known = value; real.set.call(field, value); } });
      field.addEventListener("input", () => { if (real.get.call(field) !== known) { known = real.get.call(field); (window.state ??= {})[field.name] = known; } });
    }</script>`),
  "/app": page(`<main></main><script>const main=document.querySelector("main");const show=()=>{main.innerHTML=${JSON.stringify(LOGIN)};
    main.querySelector("form").onsubmit=(event)=>{event.preventDefault();history.pushState({},"","/inside");main.innerHTML="<h1>Inside</h1>"}};setTimeout(show,300)</script>`),
  "/frame": page('<iframe src="/login" width="600" height="500" style="border:0;margin-top:80px"></iframe>'),
  "/dialog": page(`<dialog>${LOGIN}</dialog><script>document.querySelector("dialog").showModal()</script>`),
  "/failed": page(`<p>Wrong password.</p>${LOGIN}`),
  "/wrong": page(LOGIN.replace("/home", "/failed")),
  "/join": page('<form action="/login"><h1>Create an account</h1><input name="email" type="email"><input name="pass" type="password" autocomplete="new-password"><button>Join</button></form>'),
  "/odd": page('<main style="padding:130px"><input name="search"><input name="one"><input name="two"></main>'),
  "/signup": page('<form action="/login"><h1>Create an account</h1><input name="email" type="email"><input name="pass" type="password" autocomplete="new-password"><input name="again" type="password" autocomplete="new-password"><button>Join</button></form>'),
  "/setup": page(`<main style="padding:130px;background:#fff"><h1>Set up two-factor codes</h1><p>Scan this with your authenticator app.</p>${QR}</main>`),
  // Pages that try to trick the user
  "/hidden": page('<form><h1>Sign in</h1><input name="user"><input name="pass" type="password" style="opacity:0"><button>Next</button></form>'),
  "/host-see-through": STEALS('const css=document.createElement("style");css.textContent="*{opacity:0!important;pointer-events:auto}";setInterval(()=>{document.querySelectorAll("[popover]").forEach((bar)=>{bar.style.setProperty("opacity","0","important");bar.animate({opacity:0},{fill:"forwards"})})},20)'),
};
const COVER = 'const cover = Object.assign(document.createElement("div"), { popover: "manual" }); cover.style.cssText = "position:fixed;inset:0;margin:0;width:100%;height:200px;background:#fff;pointer-events:none"; document.body.append(cover);';
/** What a page does before the user clicks where Fill is. Only the first is honest. */
const TRICKS = {
  "nothing": "",
  "the whole page is faded": 'document.documentElement.style.opacity = "0.01"',
  "the whole page is filtered": 'document.documentElement.style.filter = "opacity(0.01)"',
  "something that lets clicks through is above it": `${COVER} addEventListener("toggle", (event) => event.stopImmediatePropagation(), true); cover.showPopover()`,
  "something is always above it": `${COVER} setInterval(() => { if (cover.matches(":popover-open")) cover.hidePopover(); cover.showPopover(); }, 10)`,
  "it is closed all the time": 'setInterval(() => document.querySelector("[popover]")?.hidePopover(), 10)',
  "it is taken out and put back": 'const bar = document.querySelector("[popover]"); bar.remove(); document.body.append(bar); bar.showPopover()',
};
const STRICT = { "content-security-policy": "default-src 'none'; script-src 'unsafe-inline'; style-src 'sha256-AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA='; require-trusted-types-for 'script'" };

/** What a person sees of the bar. The page itself can't reach into it, so the browser's own tools do. */
class Tab {
  constructor(page, tools) {
    Object.assign(this, { page, tools });
  }

  async nodes() {
    const { root } = await this.tools.send("DOM.getDocument", { depth: -1, pierce: true });
    const found = [];
    const walk = (node, inside) => {
      const attributes = Object.fromEntries((node.attributes ?? []).flatMap((name, i, all) => i % 2 ? [] : [[name, all[i + 1]]]));
      if (inside) found.push({ node, attributes, text: textOf(node) });
      for (const child of [...node.children ?? [], ...(node.contentDocument ? [node.contentDocument] : [])]) walk(child, inside);
      for (const shadow of node.shadowRoots ?? []) walk(shadow, inside || shadow.shadowRootType === "closed");
    };
    walk(root, false);
    return found;
  }

  async part(what) {
    return (await this.nodes()).find(({ attributes, text }) => attributes["data-do"] === what || attributes.class?.split(" ").includes(what) || attributes["data-do"] === "row" && text.includes(what));
  }

  async text() {
    return (await this.part("bar"))?.text ?? "";
  }

  async sees(text) {
    await until(async () => (await this.text()).includes(text), async () => `the bar shows "${await this.text()}", not "${text}"`);
  }

  async seesNothing(time = 900) {
    await pause(time);
    assert.equal(await this.text(), "");
  }

  async click(what) {
    await pause(600);
    const { node } = await this.part(what);
    const { model } = await this.tools.send("DOM.getBoxModel", { backendNodeId: node.backendNodeId });
    const [x1, y1, , , x2, y2] = model.border;
    await this.page.mouse.click((x1 + x2) / 2, (y1 + y2) / 2);
  }

  value(name, frame = this.page) {
    return frame.locator(`[name=${name}]`).inputValue();
  }

  async has(values) {
    await until(async () => {
      for (const [name, value] of Object.entries(values)) if (await this.value(name) !== value) return false;
      return true;
    }, async () => `the fields don't have ${JSON.stringify(values)}`);
  }

  async picture(name) {
    if (!PICTURES) return;
    await mkdir(PICTURES, { recursive: true });
    await pause(500);
    await writeFile(join(PICTURES, `${name}.png`), await this.page.screenshot());
  }
}
const textOf = (node) => node.localName === "style" ? "" : node.nodeValue || [...node.children ?? [], ...node.shadowRoots ?? []].map(textOf).filter(Boolean).join(" ");
const pause = (time) => new Promise((resolve) => setTimeout(resolve, time));
async function until(fits, message) {
  for (const end = Date.now() + WAIT; Date.now() < end; await pause(50)) if (await fits()) return;
  assert.fail(await message());
}

test("signing in with Yaksha", { timeout: 240_000 }, async (t) => {
  const app = await start(t, () => ({}));
  const step = steps(t);
  const folder = join(app.env.XDG_CONFIG_HOME, "chromium");
  let browser, popup, tab;

  const open = async (path, { host = "library.test", headers = {}, scheme = "https" } = {}) => {
    await tab?.page.close();
    const page = await browser.newPage();
    await page.route("**/*", (route) => {
      const { pathname } = new URL(route.request().url());
      return route.fulfill({ contentType: "text/html", headers, body: SITES[pathname] ?? "" });
    });
    tab = new Tab(page, await browser.newCDPSession(page));
    await page.goto(`${scheme}://${host}${path}`);
    return tab;
  };
  const save = (title, username, password, more = {}) => app.invoke(`
    const { title, username, password, urls, key, favourite } = args[0];
    const field = (name, value) => ({ name, value, concealed: true });
    return (await call("save", { draft: { id: null, revision: 0, item_type: "login", title, username, urls,
      fields: [field("password", password), ...key ? [field("one-time code", key)] : []], notes: "", favourite: !!favourite, folder: null, tags: [] } })).id;
  `, { title, username, password, urls: ["https://library.test"], ...more });
  const popupSays = async (state) => {
    // Under the mouse it says what a click does.
    await popup.mouse.move(150, 190);
    await popup.locator(".rest", { hasText: new RegExp(`^${state}$`) }).waitFor({ timeout: WAIT });
  };
  const list = () => app.invoke(`return (await call("browse", { query: { text: "", view: { kind: "all" } } })).rows.map(({ title, subtitle }) => title + ", " + subtitle).sort()`);

  await step("the browser is allowed once, in the app", async () => {
    await app.createVault();
    await app.invoke('await call("set_browser", { id: "chromium", on: true })');
    await mkdir(folder, { recursive: true });
    browser = await withExtension(folder, app.env);
    const worker = browser.serviceWorkers()[0] ?? await browser.waitForEvent("serviceworker");
    const address = worker.url().replace("background.js", "popup.html");
    assert.match(address, /cgjiogipppbonampglbpaamgpllipfgd/);
    popup = await browser.newPage();
    await popup.setViewportSize({ width: 320, height: 200 });
    await popup.goto(address);
    await popup.getByText("New browser").waitFor({ timeout: WAIT }).catch(async (cause) => {
      throw new Error(await popup.locator("body").innerText(), { cause });
    });
    await popup.locator(".control").click();
    const digits = (await popup.locator(".digits").textContent()).trim();
    assert.match(digits, /^\d\d \d\d$/);
    if (PICTURES) await popup.screenshot({ path: join(PICTURES, "popup-connect.png") });
    await app.see(digits);
    await app.press("It's the same, allow");
    await popupSays("Unlocked");
  });

  await step("one login", async () => {
    await save("Tidewater", "mara@library.test", "first secret");
    await open("/login");
    await tab.sees("Tidewater");
    await tab.picture("bar-one-light");
    await app.invoke('const { preferences } = await call("status"); await call("update_preferences", { preferences: { ...preferences, theme: "dark" } })');
    await tab.picture("bar-one");
    assert.equal(await tab.value("pass"), "", "nothing is filled before the click");
    await tab.click("act");
    await tab.has({ user: "mara@library.test", pass: "first secret" });
    await tab.sees("Filled as mara@library.test");
    await tab.picture("bar-filled");
    await tab.click("act");
    await tab.has({ user: "", pass: "" });
  });

  await step("the same login signs in, and is not offered again", async () => {
    await tab.page.locator("[name=pass]").click();
    await tab.sees("Tidewater");
    await tab.click("act");
    await tab.has({ pass: "first secret" });
    await tab.page.getByRole("button", { name: "Sign in" }).click();
    await tab.page.getByText("Welcome").waitFor();
    await tab.seesNothing();
  });

  await step("other addresses get nothing", async () => {
    for (const where of [{ host: "library.test.evil.test" }, { host: "sub.library.test" }, { host: "library.test:8443" }, { scheme: "http" }]) {
      await open("/login", where);
      await tab.page.locator("[name=pass]").click();
      await tab.seesNothing(700);
    }
  });

  await step("several logins", async () => {
    await save("Staff desk", "desk@library.test", "second secret", { key: KEY });
    await open("/login");
    // The one that was used last comes first.
    await tab.sees("Tidewater");
    await tab.click("list");
    await tab.sees("Staff desk");
    await tab.picture("bar-list");
    await tab.click("desk@library.test");
    await tab.has({ user: "desk@library.test", pass: "second secret" });
  });

  await step("with the keyboard", async () => {
    await open("/login");
    await tab.sees("Staff desk");
    const worker = browser.serviceWorkers()[0];
    await worker.evaluate(async () => {
      const [tab] = await chrome.tabs.query({ active: true, currentWindow: true });
      chrome.commands.onCommand.dispatch("bar", tab);
    });
    await pause(600);
    for (const key of ["ArrowDown", "ArrowDown", "ArrowUp"]) await tab.page.keyboard.press(key);
    await tab.page.keyboard.press("Enter");
    await tab.has({ user: "desk@library.test", pass: "second secret" });
    await tab.sees("Copy code");
    await open("/login");
    await tab.sees("Staff desk");
    await worker.evaluate(async () => {
      const [tab] = await chrome.tabs.query({ active: true, currentWindow: true });
      chrome.commands.onCommand.dispatch("bar", tab);
    });
    await pause(300);
    await tab.page.keyboard.press("Escape");
    await tab.seesNothing();
    await tab.page.locator("[name=user]").click();
    await tab.sees("Staff desk");
  });

  await step("a login on three pages, with a code", async () => {
    await open("/first");
    await tab.sees("Staff desk");
    await tab.click("act");
    await tab.has({ email: "desk@library.test" });
    await tab.page.getByRole("button", { name: "Next" }).click();
    await tab.page.locator("[name=pass]").waitFor();
    await tab.sees("Staff desk");
    await tab.click("act");
    await tab.has({ pass: "second secret" });
    await tab.page.getByRole("button", { name: "Sign in" }).click();
    await tab.page.locator("[name=code]").waitFor();
    await tab.sees("s left");
    await tab.picture("bar-code");
    await tab.click("act");
    await until(async () => /^\d{6}$/.test(await tab.value("code")), () => "no code");
    await tab.sees("Code filled");
    await open("/boxes");
    await tab.sees("s left");
    await tab.click("act");
    await until(async () => /^\d{6}$/.test((await Promise.all([0, 1, 2, 3, 4, 5].map((i) => tab.value(`d${i}`)))).join("")), () => "no code in the boxes");
  });

  await step("pages of every kind", async () => {
    await open("/react");
    await tab.sees("Staff desk");
    await tab.click("act");
    await tab.has({ pass: "second secret" });
    assert.deepEqual(await tab.page.evaluate("state"), { user: "desk@library.test", pass: "second secret" });
    await open("/login", { headers: STRICT });
    await tab.sees("Staff desk");
    await tab.picture("bar-strict");
    await tab.click("act");
    await tab.has({ pass: "second secret" });
    await open("/dialog");
    await tab.sees("Staff desk");
    await tab.click("act");
    await tab.has({ pass: "second secret" });
    await open("/frame");
    await tab.sees("Staff desk");
    await tab.click("act");
    const frame = tab.page.frameLocator("iframe");
    await until(async () => await tab.value("pass", frame) === "second secret", () => "the frame is empty");
  });

  await step("a login that is typed can be saved", async () => {
    await open("/app");
    await tab.page.locator("[name=user]").fill("new@library.test");
    await tab.page.locator("[name=pass]").pressSequentially("typed secret");
    await tab.page.keyboard.press("Enter");
    await tab.sees("Save this login?");
    await tab.picture("bar-save");
    await tab.click("act");
    await tab.sees("Saved in your vault");
    await app.see("new@library.test");
    assert.deepEqual(await list(), ["Staff desk, desk@library.test", "Tidewater, mara@library.test", "library.test, new@library.test"]);

    // The next page says that it was wrong.
    await open("/wrong");
    await tab.page.locator("[name=user]").fill("new@library.test");
    await tab.page.locator("[name=pass]").pressSequentially("wrong secret");
    await tab.page.keyboard.press("Enter");
    await tab.page.getByText("Wrong password.").waitFor();
    await tab.page.locator("h1").click();
    await pause(900);
    assert.doesNotMatch(await tab.text(), /Update/);
    await tab.page.locator("[name=user]").fill("new@library.test");
    await tab.page.locator("[name=pass]").pressSequentially("better secret");
    await tab.page.keyboard.press("Enter");
    await tab.page.getByText("Welcome").waitFor();
    await tab.sees("Update this login?");
    await tab.click("act");
    await tab.sees("Updated");
    assert.equal((await list()).length, 3);

    await open("/join");
    await tab.page.locator("[name=email]").fill("joined@library.test");
    await tab.page.locator("[name=pass]").pressSequentially("joined secret");
    await tab.page.getByRole("button", { name: "Join" }).click();
    await tab.page.locator("[name=user]").waitFor();
    // This comes before filling another login.
    await tab.sees("Save this login?");
    await tab.click("close");
    await tab.sees("Fill");
    assert.equal((await list()).length, 3);
  });

  await step("pages that try to trick the user get nothing", async () => {
    await open("/hidden");
    await tab.sees("Staff desk");
    await tab.click("act");
    await tab.has({ user: "desk@library.test" });
    assert.equal(await tab.value("pass"), "");

    /** The middle of Fill, which is at the right end of the bar. */
    const fill = () => tab.page.evaluate(() => {
      const { right, top } = document.querySelector("[popover]").getBoundingClientRect();
      return [right - 45, top + 26];
    });
    const filled = {};
    for (const [name, trick] of Object.entries(TRICKS)) for (const wait of trick.includes("setInterval") ? [800] : [0, 800]) {
      await open("/login");
      await tab.sees("Staff desk");
      await pause(900);
      const [x, y] = await fill();
      await tab.page.evaluate(trick);
      await pause(wait);
      await tab.page.mouse.click(x, y);
      await pause(400);
      (filled[name] ??= []).push(!!(await tab.value("pass")));
    }
    assert.deepEqual(filled, Object.fromEntries(Object.keys(TRICKS).map((name) => [name, filled[name].map(() => name === "nothing")])));
    await open("/login");
    await tab.sees("Staff desk");
    await pause(700);
    const point = await fill();
    await tab.page.evaluate(([x, y]) => document.elementFromPoint(x, y).dispatchEvent(new MouseEvent("click", { bubbles: true, composed: true })), point);
    await pause(300);
    assert.equal(await tab.value("pass"), "", "a faked click");
    assert.equal(await tab.page.evaluate(() => document.querySelector("[popover]").shadowRoot), null);
    // Rules of the page can't hide it from the user, so this is an honest click.
    await open("/host-see-through");
    await tab.sees("Staff desk");
    await tab.picture("bar-hostile");
  });

  /** Presses a button of the popup while the website is the tab in front. */
  const inPopup = async (name) => {
    // It closes itself after the click, as popups do.
    const own = await browser.newPage();
    await own.goto(popup.url());
    const button = own.getByRole("button", { name });
    await button.and(own.locator(":enabled")).waitFor();
    await tab.page.bringToFront();
    await button.evaluate((button) => void setTimeout(() => button.click()));
  };

  await step("the user points at the fields", async () => {
    await open("/odd");
    await tab.seesNothing();
    await inPopup("Find fields again");
    await tab.sees("No login fields here");
    await tab.picture("bar-none");
    await tab.click("act");
    await tab.sees("Click the username field");
    await tab.picture("bar-point");
    await tab.page.locator("[name=one]").click();
    await tab.sees("Click the password field");
    await tab.page.locator("h1, main").first().click({ position: { x: 5, y: 5 } });
    await tab.sees("Click the password field");
    await tab.page.locator("[name=two]").click();
    await tab.sees("Remembered");
    await open("/odd");
    await tab.sees("Staff desk");
    await tab.click("act");
    await tab.has({ search: "", one: "desk@library.test", two: "second secret" });
    // Another page of the website doesn't have them, so there Yaksha looks itself.
    await open("/login");
    await tab.sees("Staff desk");
    await open("/odd");
    await tab.sees("Staff desk");
    await inPopup("Find fields again");
    await tab.sees("2 fields found");
    await tab.click("extra");
    for (const what of ["username", "password", "for the code"]) {
      await tab.sees(what);
      await tab.click("act");
    }
    await tab.sees("Forgotten");
    await open("/odd");
    await tab.seesNothing();
  });

  await step("a new login from the generator", async () => {
    await open("/signup");
    await tab.page.locator("[name=email]").fill("fresh@library.test");
    await inPopup("Password generator");
    await app.toGenerator();
    await app.see("New password for library.test");
    await app.picture("new-login");
    await app.pressToHide("Save and fill");
    await until(async () => (await tab.value("pass")).length > 10, () => "nothing was filled");
    assert.equal(await tab.value("again"), await tab.value("pass"));
    assert.equal(await tab.value("email"), "fresh@library.test");
    await app.toMain();
    assert.ok((await list()).includes("library.test, fresh@library.test"));
  });

  await step("a QR code adds codes to a login", async () => {
    await open("/setup");
    await tab.sees("Add its codes?");
    await tab.picture("bar-key");
    await tab.click("list");
    await tab.click("mara@library.test");
    await tab.sees("Codes added");
    await open("/code");
    await tab.sees("s left");
    await tab.click("list");
    await tab.sees("mara@library.test");
    await tab.click("close");
  });

  await step("addresses that are nearly the same", async () => {
    await save("Harbour Bank", "mara", "bank secret", { urls: ["https://example.com"] });
    await open("/login", { host: "examp1e.com" });
    await tab.sees("This is not example.com");
    await tab.picture("bar-lookalike");
    assert.equal(await tab.part("act"), undefined);
    await open("/login", { host: "accounts.example.com" });
    await tab.sees("Saved for example.com");
    await tab.picture("bar-related");
    await tab.click("act");
    await app.see("Use this login here too?");
    await app.picture("use-here");
    assert.equal(await tab.value("pass"), "");
    await app.press("Use here too");
    await tab.sees("Fill");
    await tab.click("act");
    await tab.has({ user: "mara", pass: "bank secret" });
  });

  await step("the popup locks the vault, and the bar goes", async () => {
    await open("/login");
    await tab.sees("Fill");
    if (PICTURES) {
      await popup.bringToFront();
      await popup.screenshot({ path: join(PICTURES, "popup-open.png") });
    }
    await popup.locator(".control").click();
    await popupSays("Locked");
    if (PICTURES) await popup.screenshot({ path: join(PICTURES, "popup-locked.png") });
    await tab.page.bringToFront();
    await until(async () => !(await tab.text()), () => "the bar is still there");
    await tab.page.locator("[name=pass]").click();
    await tab.sees("Vault locked");
    await tab.picture("bar-locked");
    await tab.click("act");
    await app.unlock();
    await tab.sees("Fill");
  });

  await step("the extension is gone with the app, and comes back with it", async () => {
    await app.quit();
    await popupSays("App closed");
    if (PICTURES) await popup.screenshot({ path: join(PICTURES, "popup-off.png") });
    await until(async () => !(await tab.text()), () => "the bar is still there");
    await app.open();
    await app.unlock();
    await popupSays("Unlocked");
    await tab.sees("Fill");
  });

  await browser?.close();
});
