// Every kind of password, with the amount set in every way.
import assert from "node:assert/strict";
import { test } from "node:test";

import { By, Key, start, steps } from "./app.mjs";

test("the generator", async (t) => {
  const app = await start(t);
  const step = steps(t);
  const text = () => app.driver.executeScript("return document.querySelector('.gen-page output')?.textContent ?? ''");
  /** Waits for a result that fits, because each change makes a new one. */
  const makes = (fits, message) => app.wait(async () => {
    const made = await text();
    return made && fits(made);
  }, 5000, message);
  const toggle = async (name) => (await app.find(By.xpath(`//label[.//text()='${name}']/input`))).click();
  const words = (made) => made.split("-");

  await app.createVault();
  await app.press("Password generator");
  await makes((made) => made.length === 20, "no password");

  await step("the amount by buttons, arrows, typing and slider", async () => {
    await app.press("More");
    await makes((made) => made.length === 21, "More does nothing");
    await app.press("Fewer");
    await app.press("Fewer");
    await makes((made) => made.length === 19, "Fewer does nothing");
    const field = await app.input("How many characters");
    await field.sendKeys(Key.ARROW_UP, Key.PAGE_UP);
    await makes((made) => made.length === 30, "the arrows do nothing");
    await app.fill("How many characters", "500");
    await app.see("500 isn't possible here, so Yaksha uses 128.");
    await makes((made) => made.length === 128, "not the nearest amount");
    await app.accessible("70-impossible");
    await app.fill("How many characters", "24");
    await makes((made) => made.length === 24, "typing does nothing");
    await app.see("From 8 to 128.");
    await (await app.find(By.css(".gen-page input[type=range]"))).sendKeys(Key.ARROW_RIGHT);
    await makes((made) => made.length === 25, "the slider does nothing");
  });

  await step("groups, own characters and never", async () => {
    for (const group of ["a to z", "A to Z", "Symbols"]) await toggle(group);
    await makes((made) => /^\d{25}$/.test(made), "not only digits");
    await app.fill("Never use these", "012345678");
    await makes((made) => /^9{25}$/.test(made), "it uses what it must not");
    await app.fill("Also use these", "★");
    await makes((made) => /^[9★]{25}$/.test(made), "it does not use own characters");
    await app.see("Some websites refuse these characters");
    await app.fill("Never use these", "0123456789★");
    await app.see("Choose at least one group of characters.");
    await app.accessible("71-nothing-left");
    await app.fill("Never use these", "0");
    for (const group of ["a to z", "Extended ASCII", "Greek"]) await toggle(group);
    await makes((made) => /[¡-ÿ]/.test(made), "no extended characters");
    await app.accessible("72-characters");
  });

  await step("words with own ones in between", async () => {
    await app.pick("Kind", "Words");
    await makes((made) => words(made).length >= 5, "no words");
    await app.fill("Your own words", "monsoon, tiger");
    await app.pick("Letter case", "UPPER");
    await app.fill("How many random words", "4");
    await makes((made) => words(made).length >= 6 && /MONSOON/.test(made) && /TIGER/.test(made) && made === made.toUpperCase(), "own words are missing");
    await app.see("51 bits");
    await app.accessible("73-words");
  });

  await step("a seed phrase", async () => {
    await app.pick("Kind", "Seed phrase");
    await makes((made) => /^([a-z]+ ){11}[a-z]+$/.test(made), "not 12 words");
    await app.see("128 bits");
    await app.press("More");
    await makes((made) => made.split(" ").length === 15, "not 15 words");
    await app.fill("How many words", "22");
    await app.see("22 isn't possible here, so Yaksha uses 21.");
    await app.pick("Letter case", "Title");
    await app.see("Crypto wallets expect lower case.");
    await app.accessible("74-seed");
    await makes((made) => made.split(" ").length === 21, "not 21 words");
    const made = await text();
    await app.press("Copy");
    await app.see("Seed phrase copied.");
    assert.equal(await app.clipboard(), made);
  });

  await step("the choices stay until the vault locks", async () => {
    await app.press("Dashboard");
    await app.press("Password generator");
    await makes((made) => made.split(" ").length === 21, "the choices are gone");
    await app.press("Lock now");
    await app.see("Vault locked");
    await app.unlock();
    await app.settled();
    await app.press("Password generator");
    await makes((made) => made.length === 20 && !made.includes(" "), "the choices are still there");
  });
});
