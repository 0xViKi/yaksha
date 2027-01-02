// A shorter run in Firefox. Its driver can't look into the bar, so this clicks where the parts are.
// Firefox and geckodriver come from the PATH, or from FIREFOX and GECKODRIVER.
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { mkdir, writeFile } from "node:fs/promises";
import { createServer } from "node:http";
import { join } from "node:path";
import { test } from "node:test";

import { start, steps } from "../../desktop/e2e/app.mjs";
import { QR } from "./qr.mjs";

const PICTURES = process.env.PICTURES;
const UUID = "5b1f0d1c-6d2b-4b0e-9a57-0d6e0f6b6a11";
const ADDON = "yaksha@0xviki.github.io";
const LOGIN = '<!doctype html><title>Sign in</title><body style="background:#2f6f73;margin:0"><form action="/home" style="padding:150px 0 0 330px"><h1>Sign in</h1><input name="user"><input name="pass" type="password"><button>Sign in</button></form>';
const PAGES = {
  "/login": LOGIN,
  "/home": "<!doctype html><title>Home</title><h1>Welcome</h1>",
  "/code": '<!doctype html><title>Code</title><form><label>Verification code <input name="code"></label></form>',
  "/setup": `<!doctype html><title>Codes</title><body style="padding:130px"><h1>Two-factor codes</h1><p>Scan this with your authenticator app.</p>${QR}`,
};
const STRICT = "default-src 'none'; style-src 'none'";

test("signing in with Yaksha in Firefox", { timeout: 180_000 }, async (t) => {
  const site = createServer((request, response) => {
    const { pathname, search } = new URL(request.url, "http://localhost");
    response.writeHead(200, { "content-type": "text/html", ...search === "?strict" && { "content-security-policy": STRICT } });
    response.end(PAGES[pathname] ?? "");
  }).listen(0, "127.0.0.1");
  await new Promise((resolve) => site.once("listening", resolve));
  const address = `http://localhost:${site.address().port}`;
  const app = await start(t);
  const step = steps(t);

  const port = 20_000 + Math.floor(Math.random() * 20_000);
  const driver = spawn(process.env.GECKODRIVER ?? "geckodriver", ["--port", String(port), "--allow-system-access"], { env: app.env, stdio: "ignore" });
  let session;
  const ask = async (method, path, body) => {
    const response = await fetch(`http://127.0.0.1:${port}/session${session ? `/${session}` : ""}${path}`, { method, headers: { "content-type": "application/json" }, ...body && { body: JSON.stringify(body) } });
    const { value } = await response.json();
    if (!response.ok) throw new Error(`${path}: ${value.message}`);
    return value;
  };
  t.after(async () => {
    await ask("DELETE", "").catch(() => {});
    driver.kill();
    site.close();
  });
  const go = (url) => ask("POST", "/url", { url });
  const run = (script) => ask("POST", "/execute/sync", { script: `return ${script}`, args: [] });
  const until = async (script, message) => {
    for (const end = Date.now() + 10_000; Date.now() < end; await pause(100)) if (await run(script)) return;
    await picture("firefox-failed");
    assert.fail(`${message}: ${await run("document.body.innerText")}`);
  };
  const click = (x, y) => ask("POST", "/actions", { actions: [{ type: "pointer", id: "mouse", parameters: { pointerType: "mouse" }, actions: [
    { type: "pointerMove", duration: 0, x, y }, { type: "pointerDown", button: 0 }, { type: "pointerUp", button: 0 }] }] });
  const picture = async (name) => {
    if (!PICTURES) return;
    await mkdir(PICTURES, { recursive: true });
    await writeFile(join(PICTURES, `${name}.png`), await ask("GET", "/screenshot"), "base64");
  };
  /** Fill is at the right end of the bar. */
  const fill = () => run('(({ right, top }) => [Math.round(right - 45), Math.round(top + 26)])(document.querySelector(":popover-open").getBoundingClientRect())');
  const pressFill = async () => {
    await until('!!document.querySelector(":popover-open")', "no bar");
    await pause(900);
    await click(...await fill());
  };
  const value = (name) => `document.querySelector("[name=${name}]").value`;

  await step("the browser is allowed", async () => {
    await app.createVault();
    await app.invoke('await call("set_browser", { id: "firefox", on: true })');
    await app.invoke(`
      const draft = { id: null, revision: 0, item_type: "login", title: "Tidewater", username: "mara", urls: [args[0]], notes: "", favourite: false, folder: null, tags: [],
        fields: [{ name: "password", value: "first secret", concealed: true }, { name: "one-time code", value: "JBSWY3DPEHPK3PXP", concealed: true }] };
      await call("save", { draft });
    `, address);
    for (let tries = 0; !session; tries++) {
      try {
        ({ sessionId: session } = await ask("POST", "", { capabilities: { alwaysMatch: { "moz:firefoxOptions": {
          args: ["-headless", "--width=1000", "--height=800"],
          ...process.env.FIREFOX && { binary: process.env.FIREFOX },
          prefs: { "extensions.webextensions.uuids": JSON.stringify({ [ADDON]: UUID }) },
        } } } }));
      } catch (error) {
        if (tries === 20) throw error;
        await pause(250);
      }
    }
    await ask("POST", "/moz/addon/install", { path: join(import.meta.dirname, "../dist/firefox"), temporary: true });
    // Only the browser's own window may open this page.
    await ask("POST", "/moz/context", { context: "chrome" });
    await run(`openTrustedLinkIn("moz-extension://${UUID}/popup.html", "current")`);
    await ask("POST", "/moz/context", { context: "content" });
    await until('document.body.innerText.includes("New browser")', "not connected");
    await run('document.querySelector(".control").click()');
    await until('!!document.querySelector(".digits")', "no digits");
    await app.see(await run('document.querySelector(".digits").textContent'));
    await app.press("It's the same, allow");
    await until('document.body.innerText.includes("Unlocked")', "not allowed");
    await picture("firefox-popup");
  });

  await step("a login", async () => {
    for (const path of ["/login", "/login?strict"]) {
      await go(address + path);
      await pressFill();
      await until(`${value("pass")} === "first secret" && ${value("user")} === "mara"`, `nothing was filled on ${path}`);
      await picture(`firefox-${path === "/login" ? "filled" : "strict"}`);
    }
  });

  await step("a code", async () => {
    await go(`${address}/code`);
    await until('!!document.querySelector(":popover-open")', "no bar");
    await picture("firefox-code");
    await pressFill();
    await until(`/^\\d{6}$/.test(${value("code")})`, "no code");
  });

  await step("a key in a QR code", async () => {
    await go(`${address}/setup`);
    await until('!!document.querySelector(":popover-open")', "no bar");
    await picture("firefox-key");
    await pressFill();
    const key = () => app.invoke(`
      const [{ id }] = (await call("browse", { query: { text: "", view: { kind: "all" } } })).rows;
      return (await call("edit", { id })).fields.find(({ name }) => name === "one-time code").value;
    `);
    for (let tries = 0; !(await key()).includes("GEZDGNBVGY3TQOJQ"); tries++) {
      assert.ok(tries < 50, "the key is not in the login");
      await pause(100);
    }
  });

  await step("another address gets nothing", async () => {
    await go(`${address.replace("localhost", "127.0.0.1")}/login`);
    await pause(1500);
    assert.equal(await run('!!document.querySelector(":popover-open")'), false);
  });

  await step("something above the bar", async () => {
    await go(`${address}/login`);
    await until('!!document.querySelector(":popover-open")', "no bar");
    await pause(900);
    const point = await fill();
    await run(`(() => {
      addEventListener("toggle", (event) => event.stopImmediatePropagation(), true);
      const cover = Object.assign(document.createElement("div"), { popover: "manual" });
      cover.style.cssText = "position:fixed;inset:0;margin:0;width:100%;height:200px;background:#fff;pointer-events:none";
      document.body.append(cover);
      cover.showPopover();
    })()`);
    await pause(700);
    await click(...point);
    await pause(700);
    assert.equal(await run(value("pass")), "");
  });
});

const pause = (time) => new Promise((resolve) => setTimeout(resolve, time));
