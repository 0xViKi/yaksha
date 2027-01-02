// What stays in memory. The driver would keep copies of what it types, and can't follow a page whose
// process ends. So here the app runs as it does for a user, and xdotool types.
import assert from "node:assert/strict";
import { test } from "node:test";

import { PASSWORD, start } from "./app.mjs";

test("the master password is gone from memory once the vault is open", async (t) => {
  const app = await start(t);
  await app.createVault();
  await app.quit();

  const user = await app.openAsUser();
  await user.wait("the lock screen", async () => (await user.size())[0] < 500);
  await user.type(PASSWORD);
  assert.notEqual(await user.copies(PASSWORD), 0, "it is found while it is in the field, so the search works");
  await user.key("Return");
  await user.wait("the open vault", async () => (await user.size())[0] > 1000);
  await user.wait("an empty memory", async () => (await user.copies(PASSWORD)) === 0);

  await user.key("ctrl+l");
  await user.wait("the lock screen again", async () => (await user.size())[0] < 500);
  await user.type(PASSWORD);
  await user.key("Return");
  await user.wait("the vault, opened a second time", async () => (await user.size())[0] > 1000);
  await user.wait("an empty memory", async () => (await user.copies(PASSWORD)) === 0);
});
