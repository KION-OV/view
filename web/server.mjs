import http from "node:http";
import { readFile, writeFile, mkdtemp, rm, mkdir } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { spawn } from "node:child_process";
import { randomUUID, createHash } from "node:crypto";
import { isDeepStrictEqual as equal } from "node:util";
import { DatabaseSync } from "node:sqlite";

const env = process.env,
  local = env.VIEW_LOCAL === "1",
  port = Number(env.VIEW_PORT || 8980);
const origin = local ? "http://127.0.0.1:" + port : "https://view.kionov.com";
const exe = resolve(env.VIEW_BIN || "kionov-view");
const sharers = () => (env.VIEW_SHARERS || "").split(",");
if (!local && !env.VIEW_DATA) throw Error("VIEW_DATA fehlt");
if (!local) await mkdir(env.VIEW_DATA, { recursive: true, mode: 0o700 });
const db = new DatabaseSync(
  local ? ":memory:" : join(env.VIEW_DATA, "views.sqlite"),
);
db.exec(
  "CREATE TABLE IF NOT EXISTS views(id TEXT PRIMARY KEY,owner TEXT,target TEXT,expires INTEGER,body TEXT)",
);
class Denied extends Error {}
const check = (
  ok,
  message = "Zugriff fehlt, Ansicht abgelaufen oder Quelle zurückgezogen.",
) => {
  if (!ok) throw new Denied(message);
};
async function bytes(stream, max) {
  let size = 0,
    parts = [];
  for await (const part of stream) {
    size += part.length;
    check(size <= max, "Datei zu groß.");
    parts.push(part);
  }
  return Buffer.concat(parts);
}
function gate(cookie, path, q = {}) {
  const data = Buffer.from(JSON.stringify(q));
  return new Promise((ok, no) => {
    const req = http.request(
      {
        hostname: "127.0.0.1",
        port: Number(env.VIEW_GATE_PORT || 8972),
        method: "POST",
        path,
        headers: {
          Host: new URL(origin).host,
          Origin: origin,
          Cookie: cookie || "",
          "Content-Type": "application/json",
          "Content-Length": data.length,
        },
      },
      async (res) => {
        try {
          check(
            res.statusCode === 200,
            "Persönliche Anmeldung oder CDE-Recht prüfen.",
          );
          ok(JSON.parse(await bytes(res, 215000000)));
        } catch (e) {
          res.destroy();
          no(e);
        }
      },
    );
    req.setTimeout(30000, () => req.destroy(Error("timeout")));
    req.on("error", no);
    req.end(data);
  });
}
let active = 0;
async function worker(args, input = "") {
  check(active < 3, "Alle Leser sind belegt. Bitte kurz warten.");
  active++;
  try {
    const child = spawn(exe, ["--web", ...args], {
      windowsHide: true,
      timeout: args[0] === "astra" ? 310000 : 90000,
      env: {
        PATH: env.PATH,
        SystemRoot: env.SystemRoot,
        TEMP: tmpdir(),
        TMP: tmpdir(),
        RAYON_NUM_THREADS: "2",
        KIONOV_LLM_PORT: env.KIONOV_LLM_PORT,
        KIONOV_LLM_MODEL: env.KIONOV_LLM_MODEL || "kionov-local",
      },
    });
    child.stdin.on("error", () => {});
    child.stdin.end(input);
    child.stderr.resume();
    try {
      const [out, code] = await Promise.all([
        bytes(child.stdout, 256000000),
        new Promise((yes, no) => {
          child.once("error", no);
          child.once("close", yes);
        }),
      ]);
      check(
        code === 0 && out.length,
        args[0] === "astra"
          ? "Das lokale Modell ist nicht erreichbar oder lieferte keinen gültigen Vorschlag."
          : "Lesen fehlgeschlagen. Format, Modell und lokale Werkzeuge prüfen.",
      );
      return out;
    } finally {
      if (child.exitCode === null) child.kill();
    }
  } finally {
    active--;
  }
}
async function convert(buf, format, page, ref) {
  check(
    ["pdf", "ifc", "kplan"].includes(format) &&
      (!page || (format === "pdf" && Number.isSafeInteger(page) && page > 0)),
  );
  const dir = await mkdtemp(join(tmpdir(), "view-"));
  try {
    const path = join(dir, "quelle." + format);
    await writeFile(path, buf, { mode: 0o600 });
    const out = await worker(page ? [path, String(page)] : [path]);
    if (page) return out;
    const model = JSON.parse(out);
    if (ref) {
      check(model.info.hash === ref.hash);
      if (format === "kplan")
        check(
          model.info.projekt === ref.quelle.projekt_id &&
            model.info.intern === ref.quelle.digest &&
            model.info.revision === ref.quelle.revision,
        );
    }
    return model;
  } finally {
    await rm(dir, { recursive: true, force: true });
  }
}
const digest = (x) => typeof x === "string" && /^[a-f0-9]{64}$/.test(x);
async function register(api, id, z) {
  check(Number.isSafeInteger(id) && id > 0 && [0, 1].includes(z));
  const r = await api({ op: "sicht", id, z });
  check(r.id === id);
  const rows = [];
  for (const b of r.blaetter)
    for (const rev of b.rev) {
      const current = b.gilt === rev.id,
        x = rev.entscheidungen?.at(-1),
        q = rev.quelle;
      if (
        !current &&
        !(x?.aktion === "Freigeben" && x.zweck === z && x.rev === rev.id)
      )
        continue;
      if (
        !q ||
        q.beispiel !== false ||
        !q.projekt_id ||
        !q.revision ||
        !digest(q.digest) ||
        !/\.(ifc|kplan|pdf)$/i.test(rev.datei)
      )
        continue;
      rows.push({
        current,
        ref: {
          id,
          z,
          blatt: b.id,
          j: rev.id,
          plan: b.nr,
          datei: rev.datei,
          revision: rev.label,
          hash: rev.hash,
          quelle: q,
        },
      });
    }
  return rows;
}
async function verify(api, refs) {
  check(Array.isArray(refs) && refs.length === 3 && refs.some(Boolean));
  const first = refs.find(Boolean),
    rows = await register(api, first.id, first.z);
  return refs.map((r, i) => {
    if (!r) return null;
    const row = rows.find((x) => equal(x.ref, r));
    check(
      row &&
        r.quelle.projekt_id === first.quelle.projekt_id &&
        /\.pdf$/i.test(r.datei) === (i === 2),
    );
    check(
      !i || row.current,
      "Stand B oder PDF ist veraltet. Aktuellen Stand neu öffnen.",
    );
    return row.current;
  });
}
const allow = (person, id) => sharers().includes(id + ":" + person);
function stored(id, person) {
  const row = db
    .prepare("SELECT * FROM views WHERE id=? AND expires>?")
    .get(id, Date.now());
  check(row && row.target === person);
  const data = JSON.parse(row.body);
  check(row.owner === person || allow(row.owner, data.refs.find(Boolean).id));
  return data;
}
async function action(q, api, person) {
  if (q.op === "me")
    return {
      person,
      local,
      ai: !!env.KIONOV_LLM_PORT,
      projects: local ? [] : (await api({ op: "liste" })).projekte,
    };
  if (q.op === "variant") {
    check(!q.refs?.some(Boolean) && !q.key);
    return JSON.parse(
      await worker(
        ["variant"],
        JSON.stringify({
          spec: q.spec,
          value: q.value,
          form: q.form,
          input: q.input,
          action: q.action,
        }),
      ),
    );
  }
  if (q.op === "astra" || q.op === "sections") {
    if (q.op === "astra")
      check(env.KIONOV_LLM_PORT, "Kein lokales Modell konfiguriert.");
    const guard = async () => {
      if (q.key || q.refs?.some(Boolean)) {
        check(!local);
        const refs = q.key ? stored(q.key, person).refs : q.refs;
        check(equal(refs, q.refs));
        await verify(api, refs);
      }
    };
    await guard();
    const result =
      q.op === "sections"
        ? JSON.parse(
            await worker(
              ["sections"],
              JSON.stringify({
                planes: q.planes,
                objects: q.objects,
                free: q.free,
                parts: q.parts,
                blocked: q.blocked,
              }),
            ),
          )
        : JSON.parse(
            await worker(
              ["astra"],
              JSON.stringify({ frage: q.frage, kontext: q.kontext }),
            ),
          );
    await guard();
    return result;
  }
  check(!local);
  if (q.op === "list")
    return { rows: await register(api, q.id, q.z), share: allow(person, q.id) };
  if (q.op === "remove") {
    check(
      db.prepare("DELETE FROM views WHERE id=? AND owner=?").run(q.key, person)
        .changes,
    );
    return {};
  }
  if (q.op === "views") {
    db.prepare("DELETE FROM views WHERE expires<=?").run(Date.now());
    return db
      .prepare(
        "SELECT id,owner,target,expires,CASE WHEN owner=? THEN json_extract(body, '$.view.title') ELSE 'Eingang' END AS title FROM views WHERE owner=? OR target=? ORDER BY rowid DESC LIMIT 200",
      )
      .all(person, person, person);
  }
  const saved = q.key ? stored(q.key, person) : null;
  const refs = saved?.refs || q.refs;
  const current = await verify(api, refs);
  if (saved) stored(q.key, person);
  if (q.op === "open" || q.op === "verify") return { current, ...saved };
  if (q.op === "save") {
    check(
      !q.key &&
        !saved &&
        digest(q.target) &&
        (q.target === person || allow(person, refs.find(Boolean).id)),
    );
    check(
      typeof q.view?.title === "string" &&
        q.view.title.trim() &&
        q.view.title.length <= 100,
    );
    const id = randomUUID(),
      expires = Date.now() + 30 * 86400000;
    db.prepare("INSERT INTO views VALUES(?,?,?,?,?)").run(
      id,
      person,
      q.target,
      expires,
      JSON.stringify({ refs, view: q.view }),
    );
    return { id };
  }
  check(q.op === "read" && [0, 1, 2].includes(q.slot));
  const r = refs[q.slot];
  check(r);
  const { id, z, j } = r;
  const file = await api({ op: "datei", id, z, j });
  check(
    file.hash === r.hash &&
      file.plan === r.plan &&
      file.revision === r.revision &&
      file.datei === r.datei &&
      equal(file.quelle, r.quelle),
  );
  const buf = Buffer.from(file.bytes, "hex");
  check("sha256:" + createHash("sha256").update(buf).digest("hex") === r.hash);
  const result = await convert(
    buf,
    r.datei.split(".").pop().toLowerCase(),
    q.page,
    r,
  );
  await verify(api, refs);
  if (q.key) stored(q.key, person);
  return result;
}
const files = new Map([
  ["/", ["index.html", "text/html; charset=utf-8"]],
  ["/view-client.mjs", ["view-client.mjs", "text/javascript"]],
  ["/app.js", ["app.js", "text/javascript"]],
  ["/scene.js", ["scene.js", "text/javascript"]],
  ["/style.css", ["style.css", "text/css"]],
  ["/logo.png", ["../assets/KIONOV-128.png", "image/png"]],
  ["/regular.ttf", ["../assets/Inter-Regular.ttf", "font/ttf"]],
  ["/semi.ttf", ["../assets/Inter-SemiBold.ttf", "font/ttf"]],
]);
const server = http.createServer(async (req, res) => {
  res.setHeader("Cache-Control", "no-store");
  res.setHeader(
    "Content-Security-Policy",
    "default-src 'self'; connect-src 'self' https://cde.kionov.com; frame-ancestors 'none'; base-uri 'none'; object-src 'none'; form-action 'none'",
  );
  res.setHeader("X-Content-Type-Options", "nosniff");
  res.setHeader("Referrer-Policy", "no-referrer");
  function send(data, type = "application/json", code = 200) {
    res.writeHead(code, { "Content-Type": type });
    res.end(Buffer.isBuffer(data) ? data : JSON.stringify(data));
  }
  try {
    check(req.headers.host === new URL(origin).host);
    const url = new URL(req.url, origin),
      path = url.pathname;
    if (req.method === "GET" && files.has(path)) {
      const [name, type] = files.get(path);
      return send(await readFile(new URL(name, import.meta.url)), type);
    }
    check(
      req.method === "POST" &&
        req.headers.origin === origin &&
        ["/api", "/import", "/sections"].includes(path),
    );
    const cookie = req.headers.cookie;
    const { person } = local
      ? { person: "lokal" }
      : await gate(cookie, "/session");
    check(local || digest(person));
    const result =
      path === "/import"
        ? await convert(
            await bytes(req, 100000000),
            url.searchParams.get("format"),
            Number(url.searchParams.get("page")),
          )
        : await action(
            path === "/sections"
              ? { ...JSON.parse(await bytes(req, 100000000)), op: "sections" }
              : JSON.parse(await bytes(req, 262144)),
            (q) => gate(cookie, "/api", q),
            person,
          );
    if (!local) check((await gate(cookie, "/session")).person === person);
    send(result, Buffer.isBuffer(result) ? "image/png" : "application/json");
  } catch (e) {
    send(
      {
        error:
          e instanceof Denied
            ? e.message
            : "Dienst nicht verfügbar oder ungültige Daten.",
      },
      "application/json",
      403,
    );
  }
});
server.maxConnections = 64;
server.listen(port, "127.0.0.1", () => console.log(origin));
