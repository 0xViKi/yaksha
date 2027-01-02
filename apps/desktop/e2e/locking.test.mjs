import assert from "node:assert/strict";
import { test } from "node:test";

import { By, error, PASSWORD, start, steps } from "./app.mjs";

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
    await app.choose("Keep the vault open", "Until nobody uses it for 30 s");
    await app.wait(async () => {
      const alert = await app.driver.findElements(By.css(".lock-control [role=alert]"));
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
    // The first waits are short, and can be over before a slow driver looks. Each further guess makes the next one longer.
    for (let i = 0; ; i++) {
      assert.ok(i < 10, "ten wrong passwords, and no wait");
      await app.fill("Master password", `wrong guess number ${i}`);
      await app.press("Unlock");
      // The field is emptied once the guess was judged. The message can still be from the guess before.
      await app.wait(async () => !(await (await app.input("Master password")).getAttribute("value")), 20_000, "no answer to the guess");
      const answer = await app.wait(async () => (await app.driver.findElements(By.css("[role=alert]")))[0]?.getText(), 20_000, "no message");
      if (answer.startsWith("Too many wrong tries.")) break;
    }
  });

  await step("starting again during setup of a key keeps the old password", async () => {
    await app.quit();
    await app.open();
    await app.see("Vault locked");
    // The wrong guesses still make it wait, and the box can go at any moment once the password was taken.
    await app.wait(async () => {
      if ((await app.driver.getPageSource()).includes("Unlocked")) return true;
      try {
        const field = await app.driver.findElement(By.css("input[type=password]"));
        if (!(await field.getAttribute("value"))) await field.sendKeys(PASSWORD);
        const button = await app.driver.findElement(By.xpath("//button[normalize-space(.)='Unlock']"));
        if (await button.isEnabled()) await button.click();
      } catch (cause) {
        if (!(cause instanceof error.WebDriverError)) throw cause;
      }
      return false;
    }, 60_000, "it did not unlock");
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
    await app.see("Unlocked");
  });
});
