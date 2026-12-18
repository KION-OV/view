// Run with Playwright available on NODE_PATH and VIEW_BIN set to the built reader.
// All browser traffic goes to the isolated loopback gateway fixture below.
const { chromium } = require("playwright");
const { spawn } = require("node:child_process");
const fs = require("node:fs"),
  http = require("node:http"),
  path = require("node:path");
const { createHash } = require("node:crypto"),
  assert = require("node:assert/strict");
const { once } = require("node:events");
const person = (n) => String(n).repeat(64);
const a = fs.readFileSync(path.join(__dirname, "compare.ifc"), "utf8");
const models = [a, a.replaceAll("1.2", "1.5")];
const rev = models.map((s, i) => ({
  id: i + 1,
  label: "P" + i,
  datei: i + ".ifc",
  hash: "sha256:" + createHash("sha256").update(s).digest("hex"),
  quelle: {
    projekt_id: "test",
    revision: "P" + i,
    digest: person(i),
    beispiel: false,
  },
  entscheidungen: [{ aktion: "Freigeben", zweck: 0, rev: i + 1 }],
}));
const gate = http.createServer(async (req, res) => {
  const parts = [];
  for await (const p of req) parts.push(p);
  const q = JSON.parse(Buffer.concat(parts)),
    r = rev[q.j - 1];
  const result =
    req.url === "/session"
      ? { person: req.headers.cookie }
      : q.op === "liste"
        ? { projekte: [[1, "Test"]] }
        : q.op === "sicht"
          ? { id: 1, blaetter: [{ id: 1, nr: "W", gilt: 2, rev }] }
          : {
              datei: r.datei,
              revision: r.label,
              plan: "W",
              quelle: r.quelle,
              hash: r.hash,
              bytes: Buffer.from(models[q.j - 1]).toString("hex"),
            };
  res.end(JSON.stringify(result));
});
async function test() {
  const dir = fs.mkdtempSync(
    path.join(require("node:os").tmpdir(), "view-test-"),
  );
  gate.listen(0, "127.0.0.1");
  await once(gate, "listening");
  const server = spawn(
    process.execPath,
    [path.join(__dirname, "../server.mjs")],
    {
      env: {
        ...process.env,
        VIEW_PORT: "18980",
        VIEW_LOCAL: "0",
        VIEW_GATE_PORT: String(gate.address().port),
        VIEW_DATA: dir,
        VIEW_SHARERS: "1:" + person(1),
      },
    },
  );
  let browser;
  try {
    await Promise.race([
      once(server.stdout, "data"),
      once(server, "exit").then(() => {
        throw Error("Start fehlgeschlagen");
      }),
    ]);
    browser = await chromium.launch();
    const errors = [];
    async function page(n) {
      const p = await browser.newPage({
        viewport: { width: 1440, height: 900 },
      });
      p.setDefaultTimeout(8000);
      p.on("pageerror", (e) => errors.push(e.message));
      await p.route("**/*", async (route) => {
        const q = route.request();
        const req = http.request(
          {
            hostname: "127.0.0.1",
            port: 18980,
            path: new URL(q.url()).pathname + new URL(q.url()).search,
            method: q.method(),
            headers: {
              Host: "view.kionov.com",
              Origin: "https://view.kionov.com",
              Cookie: person(n),
            },
          },
          async (res) => {
            const body = [];
            for await (const b of res) body.push(b);
            await route.fulfill({
              status: res.statusCode,
              headers: { "content-type": res.headers["content-type"] },
              body: Buffer.concat(body),
            });
          },
        );
        req.end(q.postDataBuffer());
      });
      await p.goto("http://127.0.0.1:18980/");
      await p.waitForSelector('#status:has-text("Persönlich")');
      return p;
    }
    const p = await page(1);
    for (const i of [0, 1]) {
      await p.click("#cde");
      await p
        .locator("#content button")
        .nth(i * 2)
        .click();
      await p.waitForSelector("#dialog", { state: "hidden" });
    }
    await p.keyboard.press("Control+k");
    await p.keyboard.type("F-21");
    await p.keyboard.press("Enter");
    assert.match(await p.innerText("#detail"), /\+0,60 m²/);
    await p.keyboard.press("Escape");
    if (process.env.KIONOV_LLM_PORT) {
      await p.fill(
        "#question",
        "Wie hat sich das Fenster gegenüber der vorigen Fassung verändert? Ich möchte beide Versionen direkt nebeneinander prüfen.",
      );
      await p.click("#ask");
      await p.waitForSelector("#ask:enabled", { timeout: 330000 });
      const reply = await p.innerText("#proposal");
      console.log(reply);
      assert.match(reply, /vergleich/i);
      assert.match(reply, /Geändert 1/);
      assert.equal(await p.innerText("#count"), "2");
      assert.match(reply, /Höhe\s+2,00 m → 2,00 m/);
      await p.click("#apply");
      await p.waitForFunction(
        () => document.querySelector("#count").textContent === "1",
      );
    } else {
      await p.click("#isolate");
    }
    assert.equal(await p.innerText("#count"), "1");
    await p.click("#undo");
    assert.equal(await p.innerText("#count"), "2");
    await p.keyboard.press("Escape");
    const cut = p.locator("#cuts input").nth(1);
    await cut.fill("0");
    await cut.press("Enter");
    await p.waitForFunction(
      () => document.querySelector("#sections").textContent.includes("Δ Y"),
      null,
      { timeout: 30000 },
    );
    const section = await p.innerText("#sections");
    assert.match(section, /Netto 2,4000 m²/);
    assert.match(section, /Netto 3,0000 m²/);
    assert.match(section, /B − A 0,6000 m²/);
    await p.locator("#sections summary").first().click();
    await p.waitForSelector("#sections pre");
    assert.match(await p.innerText("#sections"), /Kante 1/);
    await p.click("#reset");
    await p.click("#tilt");
    const fields = p.locator("#free input");
    for (const [i, n] of ["0", "2", "0", "0"].entries())
      await fields.nth(i).fill(n);
    await p.click("#usePlane");
    await p.waitForSelector('#sections:has-text("Δ Frei")');
    assert.match(await p.innerText("#sections"), /B − A 0,6000 m²/);
    for (const [width, height] of [
      [1440, 900],
      [1280, 720],
      [720, 620],
    ]) {
      await p.setViewportSize({ width, height });
      assert(
        await p.evaluate(
          () =>
            document.body.scrollWidth <= innerWidth &&
            document.querySelector("canvas").clientWidth > 350,
        ),
      );
    }
    await p.click("#save");
    await p.fill('input[placeholder="Persönliche Kennung"]', person(2));
    await p.getByText("Gezielt weitergeben").click();
    await p.waitForSelector("#dialog", { state: "hidden" });
    const b = await page(2);
    await b.click("#account");
    await b.getByRole("button", { name: "Öffnen", exact: true }).click();
    await b.waitForSelector('#detail:has-text("+0,60")');
    await b.waitForFunction(
      () =>
        document
          .querySelector("#sections")
          .textContent.includes("B − A 0,6000 m²"),
      null,
      { timeout: 30000 },
    );
    assert.equal(await b.locator("#free input").nth(1).inputValue(), "2");
    await p.click("#account");
    await p.getByText("Widerrufen").click();
    await p.waitForSelector("#dialog", { state: "hidden" });
    await b.evaluate(() => window.dispatchEvent(new Event("focus")));
    await b.waitForSelector("#empty");
    assert.equal(await b.innerText("#count"), "0");
    if (process.env.VIEW_TEST_KPLAN) {
      const local = await page(3);
      await local.click("#open");
      await local.setInputFiles("#file", process.env.VIEW_TEST_KPLAN);
      await local
        .locator("#tree button")
        .filter({ hasText: "decke/9" })
        .click();
      const edit = () => local.locator("#detail button").click();
      await edit();
      const input = local.locator('[data-field="/typ/schichten/0/dicke"]');
      const preview = () =>
        local.getByText("Vorschau berechnen", { exact: true }).click();
      await input.fill("-3");
      await preview();
      await local.waitForSelector('[aria-invalid="true"]');
      assert(
        await local
          .locator(".profile")
          .getByText("Übernehmen", { exact: true })
          .isDisabled(),
      );
      await input.fill("0,25");
      await preview();
      await local.waitForSelector(".profile canvas");
      await local
        .locator(".profile")
        .getByText("Übernehmen", { exact: true })
        .click();
      await local.waitForSelector('#detail:has-text("0.2500")');
      await local.click("#undo");
      await local.waitForSelector('#detail:has-text("0.2000")');
      await local.click("#redo");
      await edit();
      await input.fill("0,30");
      await local
        .locator(".profile")
        .getByText("Abbrechen", { exact: true })
        .click();
      await local.click("#save");
      const [download] = await Promise.all([
        local.waitForEvent("download"),
        local.getByText("Ansicht herunterladen").click(),
      ]);
      const data = fs.readFileSync(await download.path());
      assert.equal(
        JSON.parse(data).view.edits[0][2].typ.schichten[0].dicke,
        0.25,
      );
      await local.reload();
      await local.waitForSelector('#status:has-text("Persönlich")');
      await local.click("#open");
      await local.setInputFiles("#file", process.env.VIEW_TEST_KPLAN);
      await local.waitForSelector("#tree button");
      await local.click("#restore");
      await local.setInputFiles("#file", {
        name: "Blick.json",
        mimeType: "application/json",
        buffer: data,
      });
      await local.waitForSelector('#detail:has-text("0.2500")');
      console.log(
        "OK · PLAN-Profil, Feldfehler, Vorschau, Übernahme, Rücknahme, Abbruch, Download und Wiederöffnen",
      );
    }
    assert.deepEqual(errors, []);
    console.log(
      "OK · A/B, Öffnungsfläche, Suche, Auswahl, Rücknahme, Schnittflächen und Wiederöffnen, drei Breiten, zweiter Zugriff und Widerruf",
    );
  } finally {
    await browser?.close();
    gate.close();
    if (server.exitCode === null) {
      server.kill();
      await once(server, "exit");
    }
    fs.rmSync(dir, { recursive: true, force: true });
  }
}
test().catch((e) => {
  console.error(e);
  process.exitCode = 1;
});
