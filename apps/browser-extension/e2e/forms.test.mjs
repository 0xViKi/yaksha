// Which fields the extension finds on a page. No app and no extension: only the code that looks.
import assert from "node:assert/strict";
import { join } from "node:path";
import { after, before, test } from "node:test";

import { build } from "esbuild";

import { launch } from "./browser.mjs";

let browser, page;
before(async () => {
  const { outputFiles } = await build({
    stdin: { contents: 'import { chosen, find, placeOf, roots, squares } from "./src/fields"; globalThis.look = (path) => find(roots(document), path); globalThis.fields = { chosen, placeOf, squares, page: () => roots(document) };', resolveDir: join(import.meta.dirname, "..") },
    bundle: true, write: false, format: "iife",
  });
  browser = await launch();
  page = await browser.newPage();
  await page.addInitScript({ content: outputFiles[0].text });
  await page.route("https://forms.test/", (route) => route.fulfill({ contentType: "text/html", body: "<!doctype html><body></body>" }));
});
after(() => browser.close());

/** The names of the fields that were found. */
async function look(html, path = "/") {
  await page.goto("https://forms.test/");
  await page.setContent(`<!doctype html><body>${html}</body>`);
  return page.evaluate((path) => {
    const found = look(path);
    const name = (field) => field?.name || field?.id;
    return found && Object.fromEntries(Object.entries({ user: name(found.username), pass: name(found.password), fresh: name(found.fresh), again: name(found.again), code: found.code.map(name).join() }).filter(([, value]) => value));
  }, path);
}

const FORMS = {
  "a plain form": ['<form><input name=u><input name=p type=password><button>Sign in</button></form>', { user: "u", pass: "p" }],
  "without a form": ['<div><input id=mail type=email><input id=p type=password><button>Go</button></div>', { user: "mail", pass: "p" }],
  "the password alone": ['<form><input name=p type=password autocomplete=current-password></form>', { pass: "p" }],
  "a search field before it": ['<form><input name=q type=search></form><form><input name=user><input name=p type=password></form>', { user: "user", pass: "p" }],
  "more fields between": ['<form><input name=email><input name=branch><input name=p type=password></form>', { user: "email", pass: "p" }],
  "only the username": ['<form><h1>Sign in</h1><input name=email type=email><button>Next</button></form>', { user: "email" }],
  "only the username, by the address": ['<form><input name=email type=email><button>Next</button></form>', { user: "email" }, "/login"],
  "only the username, named so": ['<form><input name=x autocomplete="username webauthn"><button>Weiter</button></form>', { user: "x" }],
  "a hidden password beside it": ['<form><h1>Log in</h1><input name=user><input name=p type=password style="opacity:0;position:absolute"><button>Next</button></form>', { user: "user" }],
  "a new account": ['<form><input name=email><input name=a type=password autocomplete=new-password><button>Join</button></form>', { user: "email", fresh: "a" }],
  "a new account, typed twice": ['<form><input name=email><input name=a type=password><input name=b type=password></form>', { user: "email", fresh: "a", again: "b" }],
  "a changed password": ['<form><input name=o type=password><input name=a type=password><input name=b type=password></form>', { pass: "o", fresh: "a", again: "b" }],
  "sign in beside a new account": ['<form><input name=e><input name=a type=password autocomplete=new-password></form><form><input name=u><input name=p type=password></form>', { user: "u", pass: "p" }],
  "a code": ['<form><label>Verification code<input name=c maxlength=6></label></form>', { code: "c" }],
  "a code, named so": ['<form><input name=x autocomplete=one-time-code inputmode=numeric></form>', { code: "x" }],
  "a code under a password": ['<form><input name=u><input name=p type=password><input name=totp></form>', { user: "u", pass: "p", code: "totp" }],
  "six boxes": [`<form>${[1, 2, 3, 4, 5, 6].map((n) => `<input name=d${n} maxlength=1>`).join("")}</form>`, { code: "d1,d2,d3,d4,d5,d6" }],
  "inside shadow roots": ['<my-login></my-login><script>customElements.define("my-login",class extends HTMLElement{connectedCallback(){this.attachShadow({mode:"open"}).innerHTML="<input name=u><input name=p type=password>"}})</script>', { user: "u", pass: "p" }],
  "in a frame of the same site": ["<iframe srcdoc='<input name=u><input name=p type=password>'></iframe>", { user: "u", pass: "p" }],
  // Nothing to fill
  "a newsletter": ['<form><h3>Newsletter</h3><input type=email name=email><button>Subscribe</button></form>', null],
  "a newsletter on a login page": ['<form><input type=email name=email><button>Subscribe</button></form>', null, "/login"],
  "a search field": ['<form><input name=q placeholder="Search accounts"><button>Search</button></form>', null],
  "a contact form": ['<form><input name=name><input name=email><input name=subject><textarea></textarea><button>Send</button></form>', null],
  "a card": ['<form><input name=cardnumber autocomplete=cc-number><input name=cvv type=password maxlength=3><input name="security code" maxlength=3></form>', null],
  "a coupon": ['<form><input name=x placeholder="Promo access code"><button>Apply</button></form>', null],
  "hidden by display": ['<form style="display:none"><input name=u><input name=p type=password></form>', null],
  "hidden by size": ['<form><input name=p type=password style="width:1px;height:1px"></form>', null],
  "hidden off the page": ['<form style="position:absolute;left:-5000px"><input name=p type=password></form>', null],
  "hidden by a faded box": ['<div style="opacity:.05"><input name=p type=password></div>', null],
  "hidden by a folded box": ['<div style="height:0;overflow:hidden"><input name=p type=password></div>', null],
  "hidden by clipping": ['<div style="clip-path:inset(50%)"><input name=p type=password></div>', null],
  "hidden in a faded frame": ["<iframe style='opacity:0' srcdoc='<input name=p type=password>'></iframe>", null],
  "switched off": ['<form><input name=p type=password disabled></form>', null],
};
for (const [name, [html, expected, path]] of Object.entries(FORMS)) {
  test(name, async () => assert.deepEqual(await look(html, path), expected));
}

test("a password that is shown is still a password", async () => {
  await look("<form><input name=u><input name=p type=password></form>");
  assert.equal(await page.evaluate(() => {
    document.querySelector("[name=p]").type = "text";
    return look("/").password.name;
  }), "p");
});

test("the form that somebody is in comes first", async () => {
  await look("<form><input name=a type=password></form><form><input name=b type=password></form>");
  assert.equal(await page.evaluate(() => {
    document.querySelector("[name=b]").focus();
    return look("/").password.name;
  }), "b");
});

test("chosen fields are found again, or not at all", async () => {
  const choose = (name) => page.evaluate((name) => fields.placeOf(fields.page(), document.querySelector(name)), name);
  const again = async (html, username) => {
    await look(html);
    return page.evaluate((username) => fields.chosen(fields.page(), { username, password: null, code: null })?.username?.dataset.it ?? null, username);
  };
  await look("<input><input id=who name=a>");
  const byId = await choose("#who");
  const byPlace = await choose("input");
  await look("<input name=b>");
  const byName = await choose("[name=b]");
  assert.equal(await again("<input><input><input id=who data-it=1>", byId), "1");
  assert.equal(await again("<input name=x><input name=b data-it=1>", byName), "1");
  assert.equal(await again("<input name=x>", byName), null, "another field in the same place is not it");
  assert.equal(await again("<input data-it=1><input>", byPlace), "1");
  assert.equal(await again("<input id=who style='opacity:0' data-it=1>", byId), null, "hidden");
  for (const wrong of ["", "{", "null", "[1]", "[null,null,-1]"]) assert.equal(await again("<input data-it=1>", wrong), null, wrong);
});

test("only a square picture beside words about codes may be a QR code", async () => {
  const count = async (html) => {
    await look(html);
    return page.evaluate(() => fields.squares(fields.page()).length);
  };
  const square = (width, height, style = "") => `<svg width=${width} height=${height} style="${style}"><path d="M0 0h9v9z"/></svg>`;
  const words = "<p>Scan this with your authenticator app</p>";
  assert.equal(await count(words + square(200, 200)), 1);
  assert.equal(await count(square(200, 200)), 0);
  assert.equal(await count(words + square(200, 100)), 0);
  assert.equal(await count(words + square(40, 40)), 0);
  assert.equal(await count(words + square(200, 200, "display:none")), 0);
  assert.equal(await count(words + square(200, 200, "position:absolute;top:5000px")), 0);
});

test("a large page is read quickly", async () => {
  await look(`${"<p><b>word</b> <a href=#>link</a></p>".repeat(10_000)}<input name=p type=password>`);
  const time = await page.evaluate(() => {
    const start = performance.now();
    look("/");
    return performance.now() - start;
  });
  assert.ok(time < 500, `${time} ms`);
});
