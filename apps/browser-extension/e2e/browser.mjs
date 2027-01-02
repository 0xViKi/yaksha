// Chromium with the extension in it. Google's Chrome no longer loads extensions this way, so it has to be Chromium.
import { existsSync } from "node:fs";
import { join } from "node:path";

import { chromium } from "playwright-core";

const SYSTEM = "/opt/pw-browsers/chromium";
const executablePath = process.env.CHROMIUM ?? (existsSync(SYSTEM) ? SYSTEM : undefined);

export const launch = () => chromium.launch({ executablePath });

export function withExtension(folder, env) {
  const extension = join(import.meta.dirname, "../dist/chromium");
  return chromium.launchPersistentContext(folder, {
    executablePath, channel: executablePath ? undefined : "chromium", headless: false,
    // The bridge has to find the app, so it needs the home folder of this test.
    env: { ...env, CHROMIUM_KEEP_HOME: "1" },
    args: ["--headless=new", "--no-proxy-server", "--host-resolver-rules=MAP * ~NOTFOUND", `--disable-extensions-except=${extension}`, `--load-extension=${extension}`],
    ignoreDefaultArgs: ["--disable-extensions"], viewport: { width: 1000, height: 700 },
  });
}
