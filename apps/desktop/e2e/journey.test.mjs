// The promise of this phase: someone can create, use, lock and recover a vault without help.
import assert from "node:assert/strict";
import { test } from "node:test";

import { By, Key, PASSWORD, start, steps } from "./app.mjs";

test("a family member creates, uses, locks and recovers a vault", async (t) => {
  const app = await start(t);
  const step = steps(t);
  let recoveryKey;
  const NEW_PASSWORD = "another set of made up words";

  await step("a short password is refused", async () => {
    await app.see("Welcome to Yaksha");
    await app.accessible("1-welcome");
    await app.fill("Master password", "short");
    await app.fill("Type it again", "short");
    await app.see("Use at least 12 characters.");
    const next = await app.driver.findElement(By.xpath("//button[normalize-space(.)='Next: vault']"));
    assert.equal(await next.isEnabled(), false);
  });

  await step("the recovery key must be typed back correctly", async () => {
    await app.fill("Master password", PASSWORD);
    await app.fill("Type it again", PASSWORD);
    await app.press("Next: vault");
    await app.see("Where should the vault live?");
    await app.see("My vault.yaksha");
    await app.accessible("1-where-vault");
    await app.press("Back");
    await app.fill("Vault name", "Family");
    await app.press("Next: vault");
    await app.see("Family.yaksha");
    await app.press("Next: backups");
    await app.see("The vault and its backups are on the same disk.");
    await app.accessible("1-where-backups");
    await app.press("Next: recovery key");
    await app.see("Your recovery key");
    await app.find(By.css(".key-groups li"));
    await app.accessible("2-recovery-key");
    await app.press("I have it");
    await app.fill("Recovery key", "AAAA-BBBB");
    await app.see("Check group 1, 2.");
    await app.accessible("3-type-key");
    await app.press("Show the key again");
    recoveryKey = await app.confirmKey();
    assert.match(recoveryKey, /^([0-9A-Z]{4}-){13}[0-9A-Z]{4}$/);
    await app.see("“Family” is ready");
    await app.accessible("3-ready");
    await app.openNewVault();
  });

  await step("an empty vault says what to do", async () => {
    await app.see("Your vault is ready");
    await app.accessible("4-empty");
  });

  await step("a login is saved with a generated password", async () => {
    await app.press("Add an item");
    await app.fill("Name", "Library card");
    await app.fill("Username", "reader@example.com");
    await app.fill("Websites", "library.example.com");
    await app.press("Generate a password");
    await app.find(By.css("dialog output:not(:empty)"));
    await app.accessible("5-generator");
    await app.press("Use this");
    await app.fill("Tags", "books, town");
    await app.accessible("6-editor");
    await app.press("Save");
    await app.see("Saved.");
    await app.see("reader@example.com");
  });

  await step("the password is hidden, shown, copied and cleared", async () => {
    await app.press("Show password");
    const shown = await (await app.find(By.css(".shown-secret"))).getText();
    assert.equal(shown.length, 20);
    await app.press("Show password in large type");
    await app.find(By.css(".large-type b"));
    assert.equal(await app.driver.executeScript("return [...document.querySelectorAll('.large-type b')].map((b) => b.textContent).join('')"), shown);
    await app.accessible("7-large-type");
    await app.press("Close");
    await app.accessible("7-item");
    await app.press("Hide password");
    await app.press("Copy password");
    await app.see("The clipboard clears in");
    assert.equal(await app.clipboard(), shown);
    await app.wait(async () => (await app.clipboard()) === "", 15_000, "the clipboard was not cleared");
  });

  await step("an older version comes back", async () => {
    await app.press("Edit");
    await app.fill("Username", "typo@example.com");
    await app.press("Save");
    await app.see("typo@example.com");
    await app.press("See 1 older version");
    await app.see("Changed: username");
    await app.see("reader@example.com");
    await app.accessible("8-history");
    await app.press("Use this version");
    await app.see("The older version is back.");
    await app.wait(async () =>
      (await app.driver.findElement(By.css(".detail")).getText()).includes("reader@example.com"), 10_000);
  });

  await step("an edit is not lost by accident", async () => {
    await app.press("Edit");
    await app.fill("Username", "not saved");
    await app.press("Cancel");
    await app.see("Discard your changes?");
    await app.press("Cancel");
    assert.equal(await (await app.input("Username")).getAttribute("value"), "not saved");
    await app.press("Cancel");
    await app.press("Discard");
    await app.see("reader@example.com");
  });

  await step("folders, favourites and search find it", async () => {
    await app.press("Folders");
    await app.press("New folder");
    await app.fill("Name", "Town");
    await app.press("Create");
    await app.see("Town");
    await app.accessible("8-folders");
    await app.press("Close folders");
    await app.press("Edit");
    await app.choose("Folder", "Town");
    await app.press("Save");
    await app.press("Favourite");
    await app.press("All items");
    await app.find(By.css("[data-id] svg[aria-label=Favourite]"));
    await app.driver.findElement(By.css("input[type=search]")).sendKeys("nothing like this");
    await app.see("Nothing here matches");
    await app.driver.findElement(By.css("input[type=search]")).sendKeys(Key.ESCAPE, "LIBRARY");
    await app.see("Library card");
    await app.driver.findElement(By.css("input[type=search]")).sendKeys(Key.ESCAPE);
  });

  await step("Trash gives it back, and deleting forever asks for the password", async () => {
    await app.press("New");
    await app.fill("Name", "Old note");
    await app.press("Save");
    await app.press("Move to Trash");
    await app.see("is in Trash.");
    await app.press("Trash");
    await (await app.item("Old note")).click();
    await app.press("Put back");
    await app.see("is back in your vault.");
    await app.press("All items");
    await (await app.item("Old note")).click();
    await app.press("Move to Trash");
    await app.press("Trash");
    await (await app.item("Old note")).click();
    await app.press("Delete forever");
    await app.fill("Master password", "wrong password here");
    await app.press("Delete forever");
    await app.see("isn't the master password");
    await app.fill("Master password", PASSWORD);
    await app.accessible("9-delete-forever");
    await app.press("Delete forever");
    await app.see("Nothing here yet.");
  });

  await step("a backup is made and proves that it works", async () => {
    await app.press("Settings");
    for (const [i, name] of ["Look", "Locking", "Copying and privacy", "Vault file", "Password and recovery", "Older versions", "Keys", "About"].entries()) {
      await app.press(name);
      await app.accessible(`10-settings-${i}`);
    }
    await app.press("Backups");
    await app.press("Take a snapshot");
    await app.press("Take it");
    await app.see("Snapshot taken.");
    await app.press("Test this snapshot");
    await app.fill("Master password", PASSWORD);
    await app.press("Test it");
    await app.see("This backup works.");
    await app.accessible("11-backup-tested");
    await app.press("Done");
  });

  await step("locking removes everything from the page", async () => {
    await app.press("Lock now");
    await app.see("Vault locked");
    const page = await app.driver.getPageSource();
    assert.ok(!page.includes("Library card") && !page.includes("reader@example.com"));
    await app.accessible("12-locked");
  });

  await step("a wrong password is explained, and the right one opens", async () => {
    await app.unlock("not the right password");
    await app.see("isn't the master password");
    await app.unlock();
    await app.see("Library card");
    await app.shortcut("l");
    await app.see("Vault locked");
  });

  await step("the recovery key brings back a forgotten vault", async () => {
    await app.press("Forgot your password?");
    await app.fill("Recovery key", recoveryKey.toLowerCase().replaceAll("-", "–"));
    await app.fill("New master password", NEW_PASSWORD);
    await app.fill("Type it again", NEW_PASSWORD);
    await app.accessible("13-recover");
    await app.press("Next: new recovery key");
    const next = await app.confirmKey();
    assert.notEqual(next, recoveryKey);
    await app.see("Library card");
    await app.press("Lock now");
    await app.unlock(PASSWORD);
    await app.see("isn't the master password");
    await app.unlock(NEW_PASSWORD);
    await app.see("Library card");
  });

  await step("a backup restores as a second vault", async () => {
    await app.press("Backups");
    await app.press("Restore the whole vault");
    await app.press("Lock and continue");
    await app.see("Your current vault isn't changed.");
    await app.find(By.css("[name=backup]"));
    await app.accessible("14-restore");
    // The user forgot the old password, so the whole history is locked again with the new one.
    await app.fill("Master password", NEW_PASSWORD);
    await app.press("Restore");
    await app.see("The backup is restored as a new vault.");
    await app.unlock(NEW_PASSWORD);
    await app.see("Library card");
  });
});
