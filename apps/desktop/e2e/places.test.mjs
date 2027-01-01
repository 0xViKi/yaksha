// The real file pickers: folders picked during setup, the recovery key as a file, and moving the vault.
import assert from "node:assert/strict";
import { execFile } from "node:child_process";
import { access, mkdir, readdir, readFile, stat } from "node:fs/promises";
import { join } from "node:path";
import { test } from "node:test";
import { promisify } from "node:util";

import { By, PASSWORD, start, steps } from "./app.mjs";

const run = promisify(execFile);

test("the vault, its backups and the recovery file go where the user says", async (t) => {
  const app = await start(t);
  const step = steps(t);
  const folder = (name) => join(app.home, name);
  for (const name of ["Documents", "Dropbox", "drive", "stick", "new"]) await mkdir(folder(name));
  const xdotool = async (...args) => (await run("xdotool", args, { env: app.env })).stdout.trim();
  /** Types a path into the system's file picker, whose window has this title. */
  const answer = async (title, path) => {
    const id = (await xdotool("search", "--sync", "--onlyvisible", "--name", title)).split("\n")[0];
    await xdotool("windowfocus", "--sync", id);
    await new Promise((resolve) => setTimeout(resolve, 500));
    if (path) {
      // The first stroke opens the field for the path, which can miss the ones right after it.
      await xdotool("type", "/");
      await new Promise((resolve) => setTimeout(resolve, 500));
      await xdotool("key", "ctrl+a");
      await xdotool("type", "--delay", "15", path);
      await new Promise((resolve) => setTimeout(resolve, 500));
    }
    await xdotool("key", path ? "Return" : "Escape");
    await app.wait(async () => !(await xdotool("search", "--onlyvisible", "--name", title).catch(() => "")), 5000, `the picker is still open: ${title}`);
  };
  const exists = (path) => access(path).then(() => true, () => false);
  const card = async (name) => {
    const button = await app.find(By.xpath(`//button[contains(@class, 'place')][.//strong[text()='${name}']]`));
    await app.still(button);
    await button.click();
  };
  let recoveryKey;

  await step("setup shows the picked folders and warns about a synced one", async () => {
    await app.fill("Master password", PASSWORD);
    await app.fill("Type it again", PASSWORD);
    await app.press("Next: vault");
    await card("Choose a folder");
    await answer("folder for the vault", folder("Dropbox"));
    await app.see("This folder looks synced by Dropbox.");
    await app.accessible("80-synced");
    await card("The folder you chose");
    await answer("folder for the vault");
    await app.see("This folder looks synced by Dropbox.");
    await card("This computer");
    await app.gone("This folder looks synced by Dropbox.");
    await card("Choose a folder");
    await answer("folder for the vault", folder("Documents"));
    await app.see(join(folder("Documents"), "My vault.yaksha"));
    await app.press("Next: backups");
    await card("Choose a folder");
    await answer("folder for backups", folder("drive"));
    await app.see(folder("drive"));
    await app.press("Next: recovery key");
    await app.see("Your recovery key");
    assert.deepEqual([...await readdir(folder("Documents")), ...await readdir(folder("drive"))], [], "something was written too early");
  });

  await step("the recovery key as a file, with a question beside the vault", async () => {
    await app.press("Save as a file");
    await answer("Save the recovery key", join(folder("Documents"), "key.txt"));
    await app.see("That folder holds your vault.");
    await app.accessible("81-risk");
    await app.press("Cancel");
    assert.equal(await exists(join(folder("Documents"), "key.txt")), false);
    const file = join(folder("stick"), "key.txt");
    await app.press("Save as a file");
    await answer("Save the recovery key", file);
    await app.see("Saved. The file is not encrypted");
    assert.equal((await stat(file)).mode & 0o777, 0o600);
    recoveryKey = await app.confirmKey();
    assert.ok((await readFile(file, "utf8")).includes(recoveryKey), "the file holds another key");
    await app.see(join(folder("Documents"), "My vault.yaksha"));
    await app.openNewVault();
    assert.ok(await exists(join(folder("Documents"), "My vault.yaksha")));
  });

  await step("the vault moves, and the old file goes when asked", async () => {
    await app.press("Settings");
    await app.press("Vault file");
    await app.press("Move it to another folder");
    await answer("new folder for the vault", folder("new"));
    await app.see("Remove the old file?");
    await app.accessible("82-moved");
    assert.ok(await exists(join(folder("Documents"), "My vault.yaksha")), "the old file went too early");
    await app.press("Remove the old file");
    await app.see("The old file is removed.");
    assert.equal(await exists(join(folder("Documents"), "My vault.yaksha")), false);
    await app.see(join(folder("new"), "My vault.yaksha"));
    await app.press("Lock");
    await app.see("Vault locked");
    await app.unlock();
    await app.settled();
  });
});
