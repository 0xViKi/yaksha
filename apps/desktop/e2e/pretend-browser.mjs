// Plays the part of a browser with Yaksha's extension: it reads the file that Yaksha wrote for the browser, starts the
// bridge that is named there, and talks to it. Use test data only.
//
//   node e2e/pretend-browser.mjs            after turning on a browser in Settings, under Browsers
import { execFileSync, spawn } from "node:child_process";
import { existsSync, readFileSync } from "node:fs";
import { homedir } from "node:os";
import { join } from "node:path";
import { createInterface } from "node:readline";
import { pathToFileURL } from "node:url";

const NAME = "io.github.0xviki.yaksha";
const ORIGIN = "chrome-extension://cgjiogipppbonampglbpaamgpllipfgd/";
const ADDON = "yaksha@0xviki.github.io";

/** Where each browser looks for the file. */
function places(env) {
  if (process.platform === "win32") {
    return ["Google\\Chrome", "Microsoft\\Edge", "Chromium", "Mozilla"].flatMap((maker) => {
      try {
        const key = `HKCU\\Software\\${maker}\\NativeMessagingHosts\\${NAME}`;
        return /REG_SZ\s+(.+?)\s*$/m.exec(execFileSync("reg", ["query", key, "/ve"], { encoding: "utf8", stdio: "pipe" }))?.[1] ?? [];
      } catch {
        return [];
      }
    });
  }
  const home = env.HOME ?? homedir();
  const mac = process.platform === "darwin";
  const config = mac ? join(home, "Library/Application Support") : env.XDG_CONFIG_HOME ?? join(home, ".config");
  const folders = mac
    ? ["Google/Chrome", "Microsoft Edge", "Vivaldi", "BraveSoftware/Brave-Browser", "Chromium", "Mozilla"]
    : ["google-chrome", "microsoft-edge", "vivaldi", "BraveSoftware/Brave-Browser", "chromium"];
  const files = folders.map((folder) => join(config, folder, "NativeMessagingHosts", `${NAME}.json`));
  return mac ? files : [...files, join(home, ".mozilla/native-messaging-hosts", `${NAME}.json`)];
}

export class PretendBrowser {
  #next = 1;
  #waiting = new Map();
  /** Everything that came without a question. */
  events = [];
  onEvent = () => {};

  /** `env` is what the browser itself was started with. */
  constructor(env = process.env) {
    const file = places(env).find(existsSync);
    if (!file) throw new Error("No browser is turned on in Yaksha.");
    const manifest = JSON.parse(readFileSync(file, "utf8"));
    const chromium = manifest.allowed_origins?.includes(ORIGIN);
    if (!chromium && !manifest.allowed_extensions?.includes(ADDON)) throw new Error(`${file} doesn't allow the extension.`);
    this.bridge = spawn(manifest.path, chromium ? [ORIGIN] : [file, ADDON], { env, stdio: ["pipe", "pipe", "inherit"] });
    this.ended = new Promise((resolve) => this.bridge.once("exit", resolve));
    let held = Buffer.alloc(0);
    this.bridge.stdout.on("data", (data) => {
      held = Buffer.concat([held, data]);
      while (held.length >= 4 && held.length >= 4 + held.readUInt32LE()) {
        const end = 4 + held.readUInt32LE();
        this.#hear(JSON.parse(held.subarray(4, end)));
        held = held.subarray(end);
      }
    });
  }

  #hear(message) {
    const { reply, error } = message;
    if (!reply && !error) {
      this.events.push(message);
      return this.onEvent(message);
    }
    const { id } = reply ?? error;
    this.#waiting.get(id)?.(reply ? reply.reply : { refused: error.error.code, message: error.error.message });
    this.#waiting.delete(id);
  }

  /** Asks, and returns the answer, or `{ refused }` with the reason. */
  ask(type, more = {}) {
    const id = this.#next++;
    const answer = new Promise((resolve) => this.#waiting.set(id, resolve));
    this.send(JSON.stringify({ id, ask: { type, ...more } }));
    return answer;
  }

  send(text) {
    const bytes = Buffer.from(text);
    const length = Buffer.alloc(4);
    length.writeUInt32LE(bytes.length);
    this.bridge.stdin.write(Buffer.concat([length, bytes]));
  }

  /** Waits for an event that fits, and forgets the ones before it. */
  async event(fits, time = 10_000) {
    for (const end = Date.now() + time; Date.now() < end; await new Promise((resolve) => setTimeout(resolve, 20))) {
      const at = this.events.findIndex(fits);
      if (at >= 0) return this.events.splice(0, at + 1).at(-1);
    }
    throw new Error(`no such event, only ${JSON.stringify(this.events)}`);
  }

  /** What the bridge notices when the browser ends. */
  close() {
    this.bridge.stdin.end();
    return this.ended;
  }
}

const HELP = `connect                ask Yaksha to allow this browser
logins ADDRESS         the logins for a page, such as https://example.com
login ADDRESS NUMBER   one of them, with its password
code ADDRESS NUMBER    its one-time code
copy ADDRESS NUMBER    let Yaksha copy that code
lock, open, quit`;

async function talk() {
  const browser = new PretendBrowser();
  let found = [];
  const lines = createInterface({ input: process.stdin, output: process.stdout, prompt: "> " });
  const say = (value) => {
    console.log(value);
    lines.prompt();
  };
  const greet = () => browser.ask("hello", { key: null });
  browser.onEvent = (event) => {
    // A browser would keep the key. This one forgets it.
    say(event.event === "allowed" ? "Allowed." : event);
    if (event.event === "app" && event.running) void greet();
  };
  void browser.ended.then(() => process.exit());
  say(HELP);
  for await (const line of lines) {
    const [word, url, number] = line.trim().split(/\s+/);
    const login = found[Number(number) - 1]?.id ?? "";
    if (word === "quit") break;
    else if (word === "connect") say(await browser.ask("connect", { name: "Pretend browser" }));
    else if (word === "logins" && url) {
      const answer = await browser.ask("logins", { url });
      found = answer.logins ?? [];
      say(answer.logins ? found.map(({ title, username }, i) => `${i + 1}. ${title}, ${username}`).join("\n") || "None." : answer);
    } else if (["login", "code", "copy"].includes(word) && number) say(await browser.ask(word === "copy" ? "copy_code" : word, { url, login, ...(word === "code" && { fill: true }) }));
    else if (word === "lock" || word === "open") say(await browser.ask(word));
    else say(HELP);
  }
  await browser.close();
}

if (import.meta.url === pathToFileURL(process.argv[1] ?? "").href) await talk();
