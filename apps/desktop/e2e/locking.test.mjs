import assert from "node:assert/strict";
import { test } from "node:test";

import { By, PASSWORD, start, steps } from "./app.mjs";

test("the vault locks by itself, and with the computer's screen", async (t) => {
  const app = await start(t);
  const step = steps(t);
  await app.createVault();

  await step("with the screen, even while an item is being written", async () => {
    await app.press("New");
    await app.fill("Name", "Half written");
    await app.lockScreen();
    await app.see("Locked with the computer's screen.");
    assert.ok(!(await app.driver.getPageSource()).includes("Half written"));
  });

  await step("after nobody used it, with a warning first", async () => {
    await app.unlock();
    await app.press("Settings");
    await app.press("Locking");
    await app.choose("Lock when nobody uses the vault for", "30 s");
    await app.wait(async () => {
      const alert = await app.driver.findElements(By.css(".clock [role=alert]"));
      return alert[0] && (await alert[0].getAttribute("textContent")).includes("The vault locks soon.");
    }, 10_000, "no warning");
    await app.wait(async () => Number(await app.driver.executeScript("return document.documentElement.dataset.drain")) >= 2, 15_000, "the light does not drain");
    await app.wait(
      async () => (await app.driver.getPageSource()).includes("Locked because nobody used it"), 45_000, "did not lock",
    );
  });

  await step("copied passwords leave the clipboard when it locks", async () => {
    await app.unlock();
    await app.press("Generate");
    await app.find(By.css("dialog output:not(:empty)"));
    await app.press("Copy");
    await app.see("copied");
    assert.notEqual(await app.clipboard(), "");
    await app.shortcut("l");
    await app.see("Vault locked");
    assert.equal(await app.clipboard(), "");
  });

  await step("too many wrong passwords make the next one wait", async () => {
    for (let i = 0; i < 6; i++) {
      await app.fill("Master password", `wrong guess number ${i}`);
      const button = await app.driver.findElement(By.xpath("//button[normalize-space(.)='Unlock']"));
      if (!(await button.isEnabled())) break;
      await button.click();
      await app.wait(async () => (await app.driver.findElements(By.css("[role=alert]"))).length, 20_000);
    }
    await app.see("Too many wrong tries.");
  });

  await step("starting again during setup of a key keeps the old password", async () => {
    await app.quit();
    await app.open();
    await app.see("Vault locked");
    await app.wait(async () => {
      await app.unlock(PASSWORD);
      await app.driver.sleep(1500);
      return (await app.driver.getPageSource()).includes("Vault unlocked");
    }, 60_000);
    await app.press("Settings");
    await app.press("Password and recovery");
    await app.fill("Current master password", PASSWORD);
    await app.fill("New master password", "a different made up phrase");
    await app.fill("Type it again", "a different made up phrase");
    await app.driver.findElement(By.xpath("//label[contains(., 'Yes, or not sure')]")).click();
    await app.press("Next: new recovery key");
    await app.see("Your new recovery key");
    await app.quit();
    await app.open();
    await app.unlock(PASSWORD);
    await app.see("Vault unlocked");
  });
});
