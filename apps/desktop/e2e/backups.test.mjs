// The backup history: snapshots, comparing, bringing back, a drive that comes and goes, and forgetting.
import assert from "node:assert/strict";
import { copyFile, mkdir, readdir, rename } from "node:fs/promises";
import { join } from "node:path";
import { test } from "node:test";

import { By, PASSWORD, start, steps } from "./app.mjs";

const SAVE = `
  const [title, value, old] = args;
  const draft = old ? await call("edit", { id: old }) : {
    id: null, revision: 0, item_type: "login", username: "reader", urls: [], notes: "", favourite: false, folder: null, tags: [],
  };
  return (await call("save", { draft: { ...draft, title, fields: [{ name: "password", value, concealed: true }] } })).id;
`;

test("a history in two places", async (t) => {
  const app = await start(t);
  const step = steps(t);
  const drive = join(app.home, "drive");
  const away = join(app.home, "away");
  await mkdir(drive);
  const historyOn = async (folder) => join(folder, (await readdir(folder)).find((name) => name.endsWith(".yaksha-history")));
  const take = async (note) => {
    await app.press("Take a snapshot");
    if (note) await app.fill("Note", note);
    await app.press("Take it");
    await app.see("Snapshot taken.");
    await app.gone("Snapshot taken.");
  };
  let bakery;

  await step("a snapshot says what changed", async () => {
    await app.createVault();
    bakery = await app.invoke(SAVE, "Bakery", "first made up one", null);
    await app.invoke(SAVE, "Museum", "second made up one", null);
    await app.press("Backups");
    await take("before the clean-up");
    await app.see("“before the clean-up”");
    await app.invoke(SAVE, "Bakery orders", "third made up one", bakery);
    await app.invoke(SAVE, "Zoo", "fourth made up one", null);
    await take();
    await app.see("Bakery orders");
    await app.see("2 changed");
    await app.accessible("90-backups");
  });

  await step("an item comes back from an older snapshot", async () => {
    await (await app.find(By.xpath("//ol//button[contains(., 'clean-up')]"))).click();
    await app.see("is different now");
    await app.accessible("91-compare");
    await app.press("Bring back Bakery");
    await app.see("“Bakery” is back as it was.");
    await app.gone("is different now");
    await app.see("The vault still has these 2 items, unchanged.");
  });

  await step("a drive gets everything, and catches up when it returns", async () => {
    await app.press("Add a place");
    await app.answer("folder for backups", drive);
    await app.find(By.xpath(`//li[.//*[text()='${drive}']]//p[contains(., 'Up to date.')]`));
    assert.equal((await readdir(drive)).length, 2, "the history and a full copy");
    await copyFile(await historyOn(drive), join(app.home, "old"));
    await rename(drive, away);
    await app.see("Not connected.");
    await take();
    await app.accessible("92-away");
    await rename(away, drive);
    await app.gone("Not connected.");
    await app.press("Check all");
    await app.see("here are complete, unchanged and in order.");
    await app.see("is complete.");
    await app.accessible("93-checked");
  });

  await step("an old file put back is noticed and repaired", async () => {
    await copyFile(join(app.home, "old"), await historyOn(drive));
    await take();
    await app.see("The history here was older than when Yaksha last saw it.");
    await app.accessible("94-went-back");
    await app.press("Got it");
    await app.gone("The history here was older");
  });

  await step("an item is forgotten in every place", async () => {
    await app.invoke(`await call("trash", { id: args[0] })`, bakery);
    await app.press("Trash");
    await (await app.item("Bakery")).click();
    await app.press("Delete forever");
    await (await app.input("Forget it in every backup too")).click();
    await app.fill("Master password", PASSWORD);
    await app.accessible("95-forget");
    await app.press("Delete forever");
    await app.see("is deleted, also from your backups.");
    await app.press("Backups");
    await app.see("Up to date.");
    await (await app.find(By.xpath("//ol//button[contains(., 'clean-up')]"))).click();
    await app.see("The vault still has this item, unchanged.");
    await app.gone("Bakery");
  });

  await step("the file on the drive restores a chosen snapshot", async () => {
    await app.wait(async () => (await readdir(drive)).length === 2, 20_000, "the old full copy is still on the drive");
    await app.press("Lock now");
    await app.see("Vault locked");
    await (await app.find(By.css(".more summary"))).click();
    await app.press("Restore a backup");
    await app.press("Choose a backup file");
    await app.answer("Choose a backup", await historyOn(drive));
    const boxes = await app.wait(async () => {
      const found = await app.driver.findElements(By.xpath("//fieldset[legend[contains(., '.yaksha-history')]]//input"));
      return found.length && found;
    });
    await app.accessible("96-restore-picked");
    await boxes.at(-1).click();
    await app.fill("Master password", PASSWORD);
    await app.press("Restore");
    await app.see("The backup is restored as a new vault.");
  });

  await step("with large text and many snapshots, everything can still be reached", async () => {
    await app.unlock();
    await app.settled();
    for (let i = 0; i < 9; i++) await app.invoke(`await call("take_snapshot", { note: "" })`);
    await app.prefer({ theme: "dark" });
    await app.press("Backups");
    await app.see("What changed");
    await app.accessible("97-dark");
    await app.prefer({ text_size: 150 });
    await app.press("Backups");
    await app.see("What changed");
    await app.accessible("98-large-text");
    await app.press("Restore the whole vault");
    await app.press("Lock and continue");
    await app.find(By.css("[name=backup]"));
    await app.fill("Master password", PASSWORD);
    await app.press("Restore");
    await app.see("The backup is restored as a new vault.");
  });
});
