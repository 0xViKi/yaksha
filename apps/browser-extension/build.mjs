// Builds the extension twice: for Chromium browsers and for Firefox. Only the manifest differs.
import { cpSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";

import { build } from "esbuild";

const here = import.meta.dirname;
const at = (...parts) => join(here, ...parts);
const { version } = JSON.parse(readFileSync(at("package.json"), "utf8"));
// The same key as in crates/yaksha-browser/src/lib.rs. It gives the extension its fixed ID.
const rust = readFileSync(at("../../crates/yaksha-browser/src/lib.rs"), "utf8");
const constant = (name) => new RegExp(`${name}: &str =\\s*"([^"]+)"`).exec(rust)[1];
const theme = readFileSync(at("../desktop/src/theme.css"), "utf8");

const sizes = [16, 32, 48, 128];
const manifest = {
  manifest_version: 3,
  name: "Yaksha (test build)",
  version,
  description: "Fills logins from the Yaksha app on this computer. Unaudited: use made-up passwords only.",
  icons: Object.fromEntries(sizes.map((size) => [size, `icons/app-${size}.png`])),
  action: { default_title: "Yaksha", default_popup: "popup.html", default_icon: { 16: "icons/off-16.png", 32: "icons/off-32.png", 48: "icons/off-48.png" } },
  // For the picture of a QR code. The browser asks for no more than for the script in every website.
  host_permissions: ["<all_urls>"],
  permissions: ["alarms", "nativeMessaging", "storage"],
  content_scripts: [{ matches: ["http://*/*", "https://*/*"], js: ["page.js"], run_at: "document_idle" }],
  commands: { bar: { suggested_key: { default: "Alt+Shift+Y" }, description: "Move to Yaksha's bar on the page" } },
  content_security_policy: { extension_pages: "default-src 'none'; script-src 'self'; style-src 'self'; font-src 'self'; connect-src 'self'; img-src 'self'" },
};
const kinds = {
  chromium: { key: constant("EXTENSION_KEY"), minimum_chrome_version: "120", background: { service_worker: "background.js" } },
  firefox: {
    background: { scripts: ["background.js"] },
    browser_specific_settings: {
      gecko: { id: constant("FIREFOX_EXTENSION"), strict_min_version: "128.0", data_collection_permissions: { required: ["none"] } },
    },
  },
};

rmSync(at("dist"), { recursive: true, force: true });
for (const [kind, more] of Object.entries(kinds)) {
  const out = at("dist", kind);
  mkdirSync(join(out, "icons"), { recursive: true });
  await build({
    entryPoints: ["background", "page", "popup"].map((name) => at("src", `${name}.ts`)),
    bundle: true,
    outdir: out,
    format: "iife",
    target: ["chrome120", "firefox128"],
    loader: { ".css": "text" },
    legalComments: "none",
    logLevel: "warning",
  });
  for (const size of sizes) cpSync(at(`../../assets/brand/extension/locked-${size}.png`), join(out, `icons/app-${size}.png`));
  for (const size of [16, 32, 48]) cpSync(at(`src/icons/off-${size}.png`), join(out, `icons/off-${size}.png`));
  for (const [name, file] of Object.entries({
    head: "space-grotesk/files/space-grotesk-latin-600-normal",
    text: "inter/files/inter-latin-400-normal",
    bold: "inter/files/inter-latin-600-normal",
    secret: "jetbrains-mono/files/jetbrains-mono-latin-500-normal",
  })) cpSync(at("node_modules/@fontsource", `${file}.woff2`), join(out, `${name}.woff2`));
  cpSync(at("src/popup.html"), join(out, "popup.html"));
  writeFileSync(join(out, "popup.css"), theme + readFileSync(at("src/parts.css"), "utf8") + readFileSync(at("src/popup.css"), "utf8"));
  writeFileSync(join(out, "manifest.json"), JSON.stringify({ ...manifest, ...more }, null, 2));
}
console.log("Built dist/chromium and dist/firefox.");
