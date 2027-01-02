// One-time codes: from the key that a website shows to the six digits on the clipboard.
import assert from "node:assert/strict";
import { createHmac } from "node:crypto";
import { test } from "node:test";

import { By, Key, start, steps } from "./app.mjs";

/** The codes of "Hello!" and four more bytes, a key that everybody uses for tests. */
const KEY = "JBSW Y3DP EHPK 3PXP";
const BYTES = Buffer.from("48656c6c6f21deadbeef", "hex");

function code(seconds) {
  const counter = Buffer.alloc(8);
  counter.writeBigUInt64BE(BigInt(Math.floor(seconds / 30)));
  const digest = createHmac("sha1", BYTES).update(counter).digest();
  return String((digest.readUInt32BE(digest.at(-1) & 15) & 0x7fffffff) % 1e6).padStart(6, "0");
}
/** The next code can begin while the test looks. */
const fits = (text) => [-2, 0, 2].some((around) => code(Date.now() / 1000 + around) === text.replace(" ", ""));

test("one-time codes", async (t) => {
  const app = await start(t);
  const step = steps(t);
  await app.createVault();

  await step("a wrong key is explained", async () => {
    await app.press("New item");
    await app.fill("Name", "Tea shop");
    await app.fill("Username", "robin@example.com");
    await app.fill("Password", "Cedar?Lamp_208 tree");
    await app.fill("Key for one-time codes", "492 039");
    await app.press("Save");
    await app.see("not the 6 digits");
    await app.accessible("70-code-key");
  });

  await step("the right one makes the same codes as any other program", async () => {
    await app.fill("Key for one-time codes", KEY);
    await app.press("Save");
    const digits = await app.find(By.css(".code .digits"));
    assert.ok(fits(await digits.getText()), await digits.getText());
    assert.ok(!(await app.driver.getPageSource()).includes("JBSWY3DP"), "the key is on the page");
    await app.accessible("71-code");
  });

  await step("they are copied from the item, the menu and the keyboard", async () => {
    const copied = async (how) => {
      await app.invoke(`await call("copy_text", { text: "before" })`);
      await how();
      await app.wait(async () => /^\d{6}$/.test(await app.clipboard()), 5000, "no code was copied");
      assert.ok(fits(await app.clipboard()));
    };
    await copied(() => app.press("Copy one-time code"));
    await copied(async () => {
      await app.driver.actions().contextClick(await app.find(By.css(".rows [data-id]"))).perform();
      await (await app.find(By.xpath("//*[@role='menuitem'][contains(., 'Copy code')]"))).click();
    });
    await copied(() => app.shortcut("t"));
  });

  await step("the code changes when its time is over", async () => {
    const shown = async () => (await app.find(By.css(".code .digits"))).getText();
    const before = await shown();
    await app.wait(async () => (await shown()) !== before, 35_000, "it stayed");
    assert.ok(fits(await shown()));
  });

  await step("an emptied key is gone", async () => {
    await app.press("Edit");
    const input = await app.input("Key for one-time codes");
    await app.driver.executeScript("arguments[0].focus(); arguments[0].select()", input);
    await input.sendKeys(Key.BACK_SPACE);
    await app.press("Save");
    await app.press("Edit");
    await app.press("Cancel");
    assert.equal((await app.driver.findElements(By.css(".code"))).length, 0);
  });
});
