import { connectView } from "./view-client.mjs";
const delegated = location.hash === "#cde";
let bridge = null;
function authorized(reg, r) {
  return (
    r.id === bridge?.id &&
    r.z === bridge.z &&
    reg.blaetter.some(
      (b) =>
        b.id === r.blatt &&
        b.gilt === r.j &&
        b.rev.some(
          (t) => t.id === r.j && t.hash === r.hash && t.datei === r.datei,
        ),
    )
  );
}
async function recheckBridge(rs) {
  if (!delegated) return;
  const reg = await bridge.register();
  if (!rs.every((r) => !r || authorized(reg, r))) {
    bridge.lock();
    throw Error("CDE-Freigabe geändert.");
  }
}
import { draw, fit, distance } from "./scene.js";
const $ = (s) => document.querySelector(s),
  all = (s) => [...document.querySelectorAll(s)];
const canvas = $("canvas"),
  dialog = $("dialog"),
  content = $("#content");
const say = (t) => ($("#status").textContent = t);
const slots = ["A · Vorher", "B · Aktuell", "PDF · Plan"];
const fresh = () => ({
  title: "Meine Ansicht",
  mode: "AB",
  center: [0, 0, 0],
  pan: [0, 0],
  span: 10,
  yaw: 0.55,
  pitch: 0.52,
  cut: [null, null, null],
  free: null,
  floor: "Alle Geschosse",
  diff: "Alle",
  id: "",
  hidden: [],
  only: "",
  pairs: [],
  page: 1,
  zoom: 1,
  rotation: {},
  cal: {},
  measures: [],
});
let v = fresh(),
  sources = [null, null, null],
  user,
  key = "",
  history = [],
  future = [],
  dirty = false,
  proposal = null,
  start = null,
  tool = "",
  scene = {},
  rows = [],
  pending = 0,
  generation = 0,
  pdf = null,
  loading = "",
  sourceIndex = 0,
  canShare = false;
const refs = () => sources.map((s) => s?.ref || null);
const hashes = () => sources.map((s) => s?.info.hash || null);
const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);
const check = (ok, msg = "Ansicht oder Eingabe ungültig.") => {
  if (!ok) throw Error(msg);
};
const run =
  (fn) =>
  async (...args) => {
    try {
      await fn(...args);
    } catch (e) {
      say(e.message);
      if (dialog.open) $("#feedback").textContent = e.message;
    }
  };
function node(tag, text, parent = content) {
  const a = document.createElement(tag);
  a.textContent = text;
  parent.append(a);
  return a;
}
function button(text, fn, parent = content) {
  const b = node("button", text, parent);
  b.onclick = run(fn);
  return b;
}
function modal(title) {
  content.replaceChildren();
  node("h3", title);
  node("p", "").id = "feedback";
  dialog.showModal();
}
$("#close").onclick = () => dialog.close();
function entry(label, value = "") {
  const a = node("input", "");
  a.placeholder = label;
  a.value = value;
  a.setAttribute("aria-label", label);
  return a;
}
async function request(path, body) {
  const res = await fetch(path, {
    method: "POST",
    headers: {
      "Content-Type":
        typeof body === "string"
          ? "application/json"
          : "application/octet-stream",
    },
    body,
    signal: AbortSignal.timeout(
      typeof body === "string" && body.startsWith('{"op":"astra"')
        ? 325000
        : 110000,
    ),
  });
  if (res.headers.get("content-type") === "image/png")
    return createImageBitmap(await res.blob());
  const data = await res.json();
  check(res.ok, data.error);
  return data;
}
const api = (q) => request("/api", JSON.stringify(q));
async function read(source, slot, page = 0, rs = refs(), saved = key) {
  if (delegated) {
    await recheckBridge(rs);
    const r = source.ref;
    const d = await bridge.original(r.j, r.hash);
    const format = r.datei.split(".").pop().toLowerCase();
    const result = await request(
      "/import?format=" + encodeURIComponent(format) + "&page=" + page,
      d.bytes,
    );
    await recheckBridge(rs);
    if (!page) {
      check(result.info.hash === r.hash);
      if (format === "kplan")
        check(
          result.info.projekt === r.quelle.projekt_id &&
            result.info.intern === r.quelle.digest &&
            result.info.revision === r.quelle.revision,
        );
    }
    return result;
  }
  if (source.ref) return api({ op: "read", refs: rs, slot, page, key: saved });
  return request(
    "/import?format=" +
      encodeURIComponent(source.file.name.split(".").pop().toLowerCase()) +
      "&page=" +
      page,
    source.file,
  );
}
function forget() {
  generation++;
  resetChat();
  drag = null;
  sources = [null, null, null];
  key = "";
  history = [];
  future = [];
  dirty = false;
  v = fresh();
  pdf?.close();
  pdf = null;
  loading = "";
  rows = [];
  canShare = false;
  cancel();
  $("#search").value = "";
  $("#question").value = "";
  $("#file").value = "";
  dialog.close();
  content.replaceChildren();
  render();
}
const discard = () => !dirty || confirm("Ungesicherte Ansicht verwerfen?");
function cancel() {
  turn++;
  $("#ask").disabled = false;
  start = tool = null;
  proposal = null;
  $("#apply").disabled = true;
  $("#proposal").textContent = "";
  canvas.classList.remove("measuring");
  $("#measure").classList.remove("active");
}
function commit(old) {
  if (!same(old, v)) {
    history.push(old);
    if (history.length > 60) history.shift();
    future = [];
    dirty = true;
  }
  cancel();
  render();
}
function change(fn) {
  const old = structuredClone(v);
  fn();
  commit(old);
}
function back(a, b) {
  if (a.length) {
    b.push(v);
    v = a.pop();
    dirty = true;
    cancel();
    render();
  }
}
$("#undo").onclick = () => back(history, future);
$("#redo").onclick = () => back(future, history);
const variants = new WeakMap();
const state = () => JSON.stringify([v.pairs, v.edits]);
async function variant(i, id, value) {
  const o = sources[i]?.objects?.[id];
  check(
    (i === 0 || i === 1) && o?.bim && !refs().some(Boolean) && !key,
    "Lokales Profil fehlt",
  );
  let cache = variants.get(o);
  if (!cache) {
    cache = new Map();
    variants.set(o, cache);
  }
  const name = JSON.stringify(value);
  if (cache.has(name)) return;
  const result = await api({ op: "variant", spec: o.bim, value });
  check(result.object && result.object.name === id, result.problem);
  check(sources[i]?.objects?.[id] === o);
  cache.set(name, result.object);
}
async function editForm(i, id) {
  const o = sources[i].objects[id];
  modal("Lokales Profil · " + id);
  const root = node("div", "");
  root.className = "profile";
  const current = () =>
    dialog.open && root.isConnected && sources[i]?.objects?.[id] === o;
  let value = structuredClone(
    v.edits?.find(([j, k]) => i === j && k === id)?.[2] ?? o.bim.source,
  );
  let input = {};
  const apply = async (next) => {
    if (next !== undefined) await variant(i, id, next);
    if (!current()) return;
    change(() => {
      v.edits = (v.edits || []).filter(([j, k]) => i !== j || k !== id);
      if (next !== undefined && !same(next, o.bim.source))
        v.edits.push([i, id, next]);
      v.measures = v.measures.filter((m) => m.page);
    });
    dialog.close();
  };
  async function refresh(action = "") {
    const scroll = root.querySelector(".fields")?.scrollTop || 0;
    root.inert = true;
    let form;
    try {
      form = await api({
        op: "variant",
        spec: o.bim,
        value,
        form: true,
        input,
        action,
      });
    } finally {
      root.inert = false;
    }
    if (!current()) return;
    input = {};
    value = form.value;
    root.replaceChildren();
    $("#feedback").textContent = form.error;
    node(
      "p",
      "Maße in PLAN-Koordinaten. Beim Übernehmen werden Modellmaße zurückgesetzt. Geänderte Ausschnitte betreffen nur den Wandkörper.",
      root,
    );
    const bar = node("div", "", root);
    bar.className = "bar";
    button("Vorschau berechnen", () => refresh(), bar);
    const accept = button(
      "Übernehmen",
      async () => {
        root.inert = true;
        try {
          await apply(value);
        } finally {
          root.inert = false;
        }
      },
      bar,
    );
    accept.disabled = !!form.error;
    button("Quelle wiederherstellen", () => apply(undefined), bar);
    button("Abbrechen", () => dialog.close(), bar);
    const grid = node("div", "", root);
    grid.className = "profileGrid";
    const fields = node("div", "", grid);
    fields.className = "fields";
    const preview = node("div", "", grid);
    for (const r of form.rows) {
      if (r.kind === "group") {
        node("h4", r.label, fields);
        continue;
      }
      if (r.kind === "action") {
        button(r.label, () => refresh(r.key), fields);
        continue;
      }
      const label = node(
        "label",
        r.label + (r.unit ? " · " + r.unit : ""),
        fields,
      );
      const field = node(r.kind === "choice" ? "select" : "input", "", label);
      if (r.kind === "choice") {
        node("option", "Auswählen", field).value = "";
        for (const [key, text] of r.choices)
          node("option", text, field).value = key;
      } else if (r.kind !== "text") field.inputMode = "decimal";
      field.value = r.text;
      field.dataset.field = r.key;
      field.oninput = () => {
        input[r.key] = field.value;
        accept.disabled = true;
        preview.textContent =
          "Eingaben geändert. Bitte Vorschau neu berechnen.";
      };
      if (r.error) {
        field.setAttribute("aria-invalid", "true");
        node("span", r.error, label).className = "problem";
      }
    }
    fields.scrollTop = scroll;
    if (form.error) {
      preview.textContent = form.error;
      if (!action) fields.querySelector("[aria-invalid]")?.focus();
      return;
    }
    node("h4", "Geometrievorschau", preview);
    const c = node("canvas", "", preview);
    c.width = 800;
    c.height = 480;
    const ctx = c.getContext("2d");
    ctx.strokeStyle = "#146f75";
    ctx.lineWidth = 2.5;
    ctx.beginPath();
    for (const [[x, y], [a, b]] of form.lines) {
      ctx.moveTo(x * 800, y * 800);
      ctx.lineTo(a * 800, b * 800);
    }
    ctx.stroke();
    for (const line of form.info) node("p", line, preview);
  }
  await refresh();
}
function index() {
  const [a, b] = sources.map((x) => ({ ...x?.objects })),
    pairs = new Map(v.pairs),
    used = new Set(pairs.values());
  for (const [i, id, value] of v.edits || []) {
    const map = i === 0 ? a : b;
    const o = variants.get(map[id])?.get(JSON.stringify(value));
    check(o, "Profil noch nicht geprüft");
    map[id] = o;
  }
  rows = [];
  function row(id, A, B, to) {
    const diff =
      !sources[0] || !sources[1]
        ? "Einzelstand"
        : !A
          ? "Neu"
          : !B
            ? "Entfallen"
            : same(A, B)
              ? "Gleich"
              : "Geändert";
    const name = (B || A).name || id;
    rows.push({
      id,
      A,
      B,
      to,
      diff,
      name,
      search: [id, to, A?.name, B?.name, (B || A).art].join(" ").toLowerCase(),
    });
  }
  for (const [id, A] of Object.entries(a)) {
    const to = pairs.get(id) || id;
    row(id, A, Object.hasOwn(b, to) ? b[to] : null, to);
  }
  for (const [id, B] of Object.entries(b))
    if (!Object.hasOwn(a, id) && !used.has(id)) row(id, null, B, id);
  rows.pairState = state();
  rows.sort((a, b) => a.name.localeCompare(b.name, "de", { numeric: true }));
}
function visible(r) {
  return (
    (!v.only || r.id === v.only) &&
    !v.hidden.includes(r.id) &&
    (v.floor === "Alle Geschosse" ||
      [r.A?.ebene, r.B?.ebene].includes(v.floor)) &&
    (v.diff === "Alle" || r.diff === v.diff)
  );
}
// Results belong to one immutable pair of sources and their active clipping planes.
// Discard late replies on source changes, undo, revocation or a new section.
let cuts = null;
const planeOK = (p) =>
  Array.isArray(p) &&
  p.length === 4 &&
  p.every((x) => Number.isFinite(x) && Math.abs(x) < 1e9) &&
  Math.hypot(...p.slice(0, 3)) >= 1e-9;
const positionOK = (x) =>
  x === null || (Number.isFinite(x) && Math.abs(x) < 1e9);
const metric = (x) =>
  x.toLocaleString("de-DE", {
    minimumFractionDigits: 4,
    maximumFractionDigits: 6,
  });
const area = (x) => metric(x) + " m²";
function reportCuts() {
  const el = $("#sections");
  el.replaceChildren();
  if (!cuts) return;
  node("h3", "Schnittflächen", el);
  if (cuts.busy) {
    node("p", "Konturen werden berechnet …", el);
    return;
  }
  if (cuts.error) {
    node("p", cuts.error, el);
    button(
      "Erneut berechnen",
      () => {
        cuts = null;
        render();
      },
      el,
    );
    return;
  }
  const row = selected(),
    values = [[], []];
  if (cuts.warnings)
    node("p", cuts.warnings + " Objekte ohne eindeutige Körperauswertung", el);
  if (!row) {
    node("p", "Für Flächen und Kanten ein Bauteil auswählen.", el);
    return;
  }
  node(
    "p",
    "Orange zeigt die geschnittene Fläche nach Begrenzung durch alle aktiven Ebenen.",
    el,
  );
  for (const [i, side] of ["A", "B"].entries()) {
    const o = row[side];
    if (!o) continue;
    node("b", side + " · " + sources[i].info.revision, el);
    for (const s of cuts.results.get(o) || []) {
      const plane =
        ["X", "Y", "Z", "Frei"][s.axis] + " = " + metric(s.level) + " m";
      if (s.axis === 3)
        node("p", "Normale " + s.normal.map(metric).join(" / "), el);
      if (s.warning) {
        node("p", plane + " · Gesperrt · " + s.warning, el).className =
          "blocked";
        continue;
      }
      if (s.parts > 1 || s.shells > 1)
        node(
          "p",
          s.parts +
            " Teilkörper · " +
            s.shells +
            " Hüllen · vereinigter Schnitt",
          el,
        );
      if (s.net == null) {
        node(
          "p",
          plane + " · " + (s.warning || "Keine durchtrennte Fläche"),
          el,
        );
        continue;
      }
      values[i][s.axis] = s.net;
      node(
        "p",
        plane +
          "\nBrutto " +
          area(s.gross) +
          "\nÖffnungen −" +
          area(s.openings) +
          "\nNetto " +
          area(s.net),
        el,
      );
      for (const [j, r] of s.rings.entries()) {
        const block = node("details", "", el);
        node(
          "summary",
          (r.hole ? "Öffnung " : "Außenkontur ") +
            (j + 1) +
            " · " +
            area(r.area),
          block,
        );
        node("p", "Umfang " + metric(r.perimeter) + " m", block);
        block.ontoggle = () => {
          if (!block.open || block.querySelector("pre")) return;
          const xyz = (p) => "(" + p.map(metric).join(" / ") + ")";
          node(
            "pre",
            r.points
              .map(
                (p, n) =>
                  "Kante " +
                  (n + 1) +
                  " · " +
                  metric(r.lengths[n]) +
                  " m\n" +
                  xyz(p) +
                  " → " +
                  xyz(r.points[(n + 1) % r.points.length]),
              )
              .join("\n"),
            block,
          );
        };
      }
    }
  }
  for (let j = 0; j < 4; j++)
    if (values.every((v) => Number.isFinite(v[j])))
      node(
        "p",
        "Δ " +
          ["X", "Y", "Z", "Frei"][j] +
          " · B − A " +
          area(values[1][j] - values[0][j]),
        el,
      );
}
function updateSections() {
  const token = JSON.stringify([generation, hashes(), v.cut, v.free, v.edits]);
  if (
    v.mode === "PDF" ||
    (!v.free && v.cut.every((x) => x === null)) ||
    !rows.length
  ) {
    cuts = null;
    reportCuts();
    return;
  }
  if (cuts?.token === token) {
    reportCuts();
    return;
  }
  const task = (cuts = {
    token,
    busy: true,
    results: new WeakMap(),
    warnings: 0,
  });
  reportCuts();
  setTimeout(async () => {
    if (cuts !== task) return;
    try {
      await recheckBridge(refs());
      if (cuts !== task) return;
      const models = rows.flatMap((r) => [r.A, r.B]).filter(Boolean);
      let i = 0;
      while (i < models.length) {
        const batch = [];
        let size = 0;
        while (i < models.length && size < 50000 && batch.length < 2000) {
          const o = models[i++];
          batch.push(o);
          size += o.flaechen.length;
        }
        const result = await request(
          "/sections",
          JSON.stringify({
            refs: refs(),
            key,
            planes: v.cut,
            free: v.free,
            parts: batch.map((o) => o.parts || []),
            blocked: batch.map((o) => !!o.blocked),
            objects: batch.map((o) => o.flaechen),
          }),
        );
        if (task !== cuts) return;
        check(result.length === batch.length);
        result.forEach((list, j) => {
          if (list.some((x) => x.warning)) task.warnings++;
          task.results.set(batch[j], list);
        });
      }
      await recheckBridge(refs());
    } catch (e) {
      task.error = e.message;
      task.results = new WeakMap();
    }
    if (task === cuts) {
      task.busy = false;
      reportCuts();
      drawNow();
    }
  }, 120);
}

function items() {
  const result = [];
  for (const r of rows.filter(visible)) {
    for (const side of ["A", "B"]) {
      const o = r[side];
      if (
        !o ||
        !v.mode.includes(side) ||
        (side === "A" && v.mode === "AB" && r.diff === "Gleich")
      )
        continue;
      if (o.art === "IFCOPENINGELEMENT" && v.id !== r.id) continue;
      result.push({
        id: r.id,
        o,
        caps: cuts && !cuts.busy ? cuts.results.get(o) || [] : [],
        color: v.mode === "AB" && r.diff !== "Gleich" ? side : "same",
      });
    }
  }
  return result;
}
function drawNow() {
  const s = sources[2];
  if (v.mode === "PDF" && s) {
    const id = s.info.hash + ":" + v.page;
    if (loading !== id) {
      loading = id;
      pdf?.close();
      pdf = null;
      const g = generation;
      read(s, 2, v.page)
        .then((p) => {
          if (g === generation && loading === id) {
            pdf = p;
            drawNow();
          } else p.close();
        })
        .catch((e) => {
          if (g === generation) {
            loading = "";
            say(e.message);
          }
        });
    }
  }
  scene = draw(canvas, v, items(), pdf, start);
}
new ResizeObserver(drawNow).observe(canvas);
const selected = () => rows.find((r) => r.id === v.id);
function pick(id) {
  change(() => {
    v.id = id;
    const row = selected();
    if (!visible(row)) {
      v.only = "";
      v.hidden = v.hidden.filter((x) => x !== id);
      v.floor = "Alle Geschosse";
      v.diff = "Alle";
    }
    if (v.mode === "PDF" || (v.mode !== "AB" && !row[v.mode]))
      v.mode = sources[0] && sources[1] ? "AB" : sources[0] ? "A" : "B";
  });
  $("nav").classList.remove("visible");
}
function tree() {
  const el = $("#tree");
  el.replaceChildren();
  const query = $("#search").value.trim().toLowerCase();
  const found = rows.filter((r) =>
    query ? r.search.includes(query) : visible(r),
  );
  $("#count").textContent = found.length;
  let n = 0;
  function more() {
    for (const r of found.slice(n, n + 100)) {
      const b = button(r.name, () => pick(r.id), el);
      b.classList.toggle("active", r.id === v.id);
      node("small", r.diff + " · " + (r.B || r.A).art, b);
    }
    n += 100;
    if (n < found.length) {
      const b = button(
        "Weitere anzeigen",
        () => {
          b.remove();
          more();
        },
        el,
      );
    }
  }
  more();
}
const fmt = (x) =>
  x == null
    ? "offen"
    : Number(x.toFixed(5)).toLocaleString("de-DE", {
        minimumFractionDigits: 2,
        maximumFractionDigits: 5,
      }) + " m";
function detail(r) {
  if (!r) return "Wähle ein Bauteil im Modell oder in der Liste.";
  const { A: a, B: b } = r;
  let t = [
    r.name,
    r.diff,
    r.id,
    r.to !== r.id ? "→ " + r.to : "",
    (b || a).ebene,
  ];
  for (const [k, l] of [
    ["breite", "Breite"],
    ["hoehe", "Höhe"],
    ["bruestung", "Brüstung"],
  ])
    if (a?.[k] != null || b?.[k] != null)
      t.push(l + "   " + fmt(a?.[k]) + " → " + fmt(b?.[k]));
  if ([a?.breite, a?.hoehe, b?.breite, b?.hoehe].every(Number.isFinite)) {
    const delta = b.breite * b.hoehe - a.breite * a.hoehe;
    t.push(
      "Rechteckige Öffnung " +
        (delta > 0 ? "+" : "") +
        delta.toFixed(2).replace(".", ",") +
        " m²",
    );
  }
  for (const k of new Set([
    ...Object.keys(a?.eigenschaften || {}),
    ...Object.keys(b?.eigenschaften || {}),
  ]))
    t.push(
      k +
        "   " +
        (a?.eigenschaften[k] ?? "offen") +
        " → " +
        (b?.eigenschaften[k] ?? "offen"),
    );
  return t.filter(Boolean).join("\n");
}
function render() {
  if (rows.pairState !== state()) index();
  const box = $("#slots");
  box.replaceChildren();
  slots.forEach((l, i) => {
    const s = sources[i];
    const b = button(l, () => choose(i), box);
    node(
      "small",
      s ? (s.old ? "Historisch · " : "") + s.name : "＋ Datei öffnen",
      b,
    );
    if (s) b.title = s.info.hash;
  });
  $("#empty").hidden = sources.some(Boolean);
  $("#report").textContent = sources
    .map((s) =>
      s
        ? [
            s.name,
            JSON.stringify(s.info, null, 2),
            s.ref && JSON.stringify(s.ref, null, 2),
            ...s.warnings,
          ]
            .filter(Boolean)
            .join("\n")
        : "",
    )
    .join("\n");
  $("#diff").value = v.diff;
  const f = $("#floor");
  f.replaceChildren();
  for (const e of new Set([
    "Alle Geschosse",
    ...rows.flatMap((r) => [r.A?.ebene, r.B?.ebene]).filter(Boolean),
  ]))
    node("option", e, f);
  f.value = v.floor;
  tree();
  $("#detail").textContent = detail(selected());
  const row = selected();
  if (row && !refs().some(Boolean) && !key)
    for (const [i, obj] of [row.A, row.B].entries()) {
      if (obj?.bim)
        button(
          ["A", "B"][i] + " · Profil lokal korrigieren",
          () => editForm(i, i ? row.to : row.id),
          $("#detail"),
        );
    }
  $("#undo").disabled = !history.length;
  $("#redo").disabled = !future.length;
  for (const s of ["#hide", "#isolate", "#pair"]) $(s).disabled = !selected();
  $("#save").disabled = !sources.some(Boolean);
  $("#sheet").hidden = v.mode !== "PDF";
  $("#cuts").hidden = v.mode === "PDF";
  $("#free").hidden = v.mode === "PDF" || !v.free;
  $("#tilt").classList.toggle("active", !!v.free);
  all("#free input").forEach((a, i) => (a.value = v.free?.[i] ?? ""));

  $("#page").textContent =
    v.page +
    " / " +
    (sources[2]?.info.seiten || 0) +
    (v.cal[v.page] ? " · " + fmt(v.cal[v.page].length) : " · ohne Maßstab");
  all("[data-mode]").forEach((b, i) => {
    b.classList.toggle("active", b.dataset.mode === v.mode);
    b.disabled = ![
      sources[0],
      sources[0] && sources[1],
      sources[1],
      sources[2],
    ][i];
  });
  all("#cuts input").forEach((a, i) => (a.value = v.cut[i] ?? ""));
  $("#state").textContent =
    (dirty ? "● " : "") +
    (sources[0]?.old ? "A historisch · " : "") +
    (v.mode === "AB" ? "A orange · B türkis" : v.mode);
  updateSections();
  drawNow();
}
function choose(i) {
  check(user, "Bitte zuerst anmelden.");
  if (delegated) return $("#cde").click();
  check(!key, "Verknüpfte Ansicht über das Konto schließen.");
  const f = $("#file");
  f.accept =
    i === 2
      ? ".pdf"
      : i === 3
        ? ".json"
        : i === 4
          ? ".pdf,.ifc,.kplan"
          : ".ifc,.kplan";
  sourceIndex = i;
  f.value = "";
  f.click();
}
$("#open").onclick = run(() => (user ? choose(4) : location.assign("/login")));
$("#restore").onclick = run(() => choose(3));
$("#file").onchange = run(async (e) => {
  const file = e.target.files[0];
  if (!file) return;
  if (sourceIndex === 3) {
    check(file.size < 4194304);
    const pack = JSON.parse(await file.text());
    check(
      pack.schema === "kionov.view-web/1" &&
        same(pack.hashes, hashes()) &&
        !refs().some(Boolean),
      "Zuerst dieselben Dateien in A, B und PDF öffnen. Prüfsummen stimmen nicht überein.",
    );
    if (discard()) {
      const snapshot = JSON.stringify(hashes());
      for (const [i, id, value] of pack.view.edits || [])
        await variant(i, id, value);
      check(snapshot === JSON.stringify(hashes()));
      restore(pack.view);
    }
  } else
    await load(
      sourceIndex === 4 ? (/\.pdf$/i.test(file.name) ? 2 : 0) : sourceIndex,
      { file, name: file.name },
    );
});
async function load(i, s) {
  check(
    !key && !pending,
    "Quelle wird gelesen oder geteilte Ansicht ist geöffnet.",
  );
  if (!discard()) return;
  const before = JSON.stringify(v);
  const g = generation;
  pending++;
  say("Lese " + s.name + " …");
  try {
    const rs = refs();
    rs[i] = s.ref || null;
    const result = await read(s, i, 0, rs);
    if (g !== generation) return;
    if (before !== JSON.stringify(v) && !discard()) return;
    if (i < 2 && sources[1 - i]) {
      const a = result.info,
        b = sources[1 - i].info;
      if (
        (a.format === b.format &&
          a.projekt &&
          b.projekt &&
          a.projekt !== b.projekt) ||
        !same(a.karte, b.karte) ||
        !same(a.ursprung, b.ursprung)
      ) {
        check(
          confirm(
            "Projekt oder Koordinatenbezug weicht ab. Unveränderte Projektkoordinaten trotzdem vergleichen?",
          ),
          "Öffnen abgebrochen.",
        );
        result.warnings.push(
          "Projekt oder Koordinatenbezug weicht ab. Keine automatische Umrechnung.",
        );
      }
    }
    resetChat();
    sources[i] = { ...s, ...result };
    if (!s.ref && result.info.format !== "kplan") result.info.revision = s.name;
    v = fresh();
    v.mode = i === 2 ? "PDF" : sources[0] && sources[1] ? "AB" : i ? "B" : "A";
    history = [];
    future = [];
    dirty = false;
    loading = "";
    cancel();
    index();
    fit(v, items());
    render();
    dialog.close();
    $("nav").classList.remove("visible");
    say(
      result.warnings.length
        ? result.warnings.length + " Warnungen · Quellenbericht prüfen"
        : "Ziehen dreht · Umschalt + Ziehen verschiebt · Mausrad zoomt",
    );
  } finally {
    pending--;
  }
}
$("#search").oninput = () => {
  $("nav").classList.add("visible");
  tree();
};
$("#search").onkeydown = (e) => {
  if (e.key === "Enter") $("#tree button")?.click();
};
for (const k of ["diff", "floor"])
  $("#" + k).onchange = (e) => change(() => (v[k] = e.target.value));
$("#left").onclick = () => {
  $("aside").classList.remove("visible");
  $("nav").classList.toggle("visible");
};
$("#right").onclick = () => {
  $("nav").classList.remove("visible");
  $("aside").classList.toggle("visible");
};
all("[data-mode]").forEach(
  (b) =>
    (b.onclick = () =>
      change(() => {
        v.mode = b.dataset.mode;
        v.pan = [0, 0];
      })),
);
all("#cuts input").forEach((a, i) => {
  a.onchange = () => {
    const x = a.value === "" ? null : a.valueAsNumber;
    if (a.validity.badInput || !positionOK(x)) {
      say(
        "Ungültige Schnittposition. Meterwert zwischen −10⁹ und 10⁹ eingeben.",
      );
      a.value = v.cut[i] ?? "";
      return;
    }
    change(() => (v.cut[i] = x));
  };
  a.onkeydown = (e) => {
    if (e.key === "Enter") a.blur();
  };
});
$("#reset").onclick = () =>
  change(() => {
    v.cut = [null, null, null];
    v.free = null;
  });
$("#tilt").onclick = () => {
  if (!v.free) change(() => (v.free = [0, 0, 1, 0]));
  $("#free input").focus();
};
$("#removePlane").onclick = () => change(() => (v.free = null));
function applyPlane(reverse) {
  const p = all("#free input").map((x) => x.valueAsNumber);
  if (!planeOK(p)) {
    say("Ungültige Normale oder Position. Die bisherige Ebene gilt weiter.");
    return;
  }
  change(() => (v.free = reverse ? p.map((x) => -x) : p));
}
$("#usePlane").onclick = () => applyPlane(false);
$("#invert").onclick = () => applyPlane(true);
$("#free").onkeydown = (e) => {
  if (e.key === "Enter" && e.target.tagName === "INPUT") applyPlane(false);
};

$("#fit").onclick = () =>
  change(() => {
    fit(v, items());
    v.zoom = 1;
  });
$("#top").onclick = () =>
  change(() => {
    v.pitch = Math.PI / 2;
    v.yaw = 0;
    if (v.mode === "PDF") v.mode = "AB";
  });
$("#hide").onclick = () => change(() => v.hidden.push(v.id));
function isolate() {
  v.hidden = [];
  v.only = v.id;
  v.floor = "Alle Geschosse";
  v.diff = "Alle";
  fit(v, items());
}
$("#isolate").onclick = () => change(isolate);
$("#show").onclick = () =>
  change(() => {
    v.hidden = [];
    v.only = "";
    v.diff = "Alle";
    v.floor = "Alle Geschosse";
    fit(v, items());
  });
$("#pair").onclick = run(() => {
  const r = selected();
  if (r.to !== r.id)
    return change(() => (v.pairs = v.pairs.filter(([id]) => id !== v.id)));
  check(
    r.diff === "Entfallen",
    "Wähle ein entfallenes Bauteil aus A für die manuelle Zuordnung.",
  );
  modal("Neue Kennung in B wählen");
  for (const b of rows.filter((x) => x.diff === "Neu"))
    button(b.name + " · " + b.id, () => {
      change(() => v.pairs.push([v.id, b.id]));
      dialog.close();
    });
  if (!content.querySelector("button"))
    node("p", "Keine freien Kennungen in B.");
});
for (const [id, delta] of [
  ["prev", -1],
  ["next", 1],
])
  $("#" + id).onclick = () =>
    change(() => {
      v.page = Math.max(1, Math.min(sources[2].info.seiten, v.page + delta));
      v.pan = [0, 0];
      v.zoom = 1;
    });
$("#rotate").onclick = () =>
  change(() => (v.rotation[v.page] = ((v.rotation[v.page] || 0) + 1) % 4));
function measure(kind) {
  if (tool === kind) {
    cancel();
    drawNow();
    return;
  }
  cancel();
  check(
    v.mode !== "PDF" || kind === "cal" || v.cal[v.page],
    "Zuerst eine bekannte Strecke kalibrieren.",
  );
  tool = kind;
  canvas.classList.add("measuring");
  $("#measure").classList.add("active");
  say(
    v.mode === "PDF"
      ? "Zwei Punkte auf dem Blatt wählen."
      : "Zwei Punkte auf sichtbaren Modellkanten wählen.",
  );
}
$("#measure").onclick = run(() => measure("distance"));
$("#calibrate").onclick = () => measure("cal");
let drag;
canvas.onpointerdown = (e) => {
  if (drag) return;
  canvas.setPointerCapture(e.pointerId);
  drag = {
    x: e.offsetX,
    y: e.offsetY,
    old: structuredClone(v),
    pan: e.shiftKey || e.button !== 0 || v.mode === "PDF",
    id: e.pointerId,
  };
};
canvas.oncontextmenu = (e) => e.preventDefault();
canvas.onpointermove = (e) => {
  if (drag?.id !== e.pointerId) return;
  const x = e.offsetX - drag.x,
    y = e.offsetY - drag.y,
    o = drag.old;
  if (Math.hypot(x, y) < 3 && !drag.moved) return;
  drag.moved = true;
  if (drag.pan)
    v.pan = [o.pan[0] + x / canvas.width, o.pan[1] + y / canvas.height];
  else {
    v.yaw = o.yaw + x * 0.009;
    v.pitch = Math.max(
      -Math.PI / 2,
      Math.min(Math.PI / 2, o.pitch + y * 0.009),
    );
  }
  drawNow();
};
canvas.onpointercancel = () => {
  if (drag) {
    v = drag.old;
    drag = null;
    drawNow();
  }
};
canvas.onpointerup = run((e) => {
  if (drag?.id !== e.pointerId) return;
  const d = drag;
  drag = null;
  if (d.moved) return commit(d.old);
  const x = e.offsetX,
    y = e.offsetY;
  if (!tool) {
    const id = scene.pick?.(x, y);
    if (id) pick(id);
    return;
  }
  const p = scene.point?.(x, y);
  check(p, "Punkt näher an der Kante oder innerhalb des Blatts wählen.");
  if (!start) {
    start = p;
    drawNow();
    say("Endpunkt wählen");
    return;
  }
  const len = distance(start, p);
  check(len > 1e-8, "Strecke ist zu kurz.");
  const page = v.mode === "PDF" ? v.page : 0;
  if (tool === "cal") {
    const input = prompt("Länge der Referenzstrecke in Metern");
    if (input === null) {
      cancel();
      drawNow();
      return;
    }
    const length = Number(input.replace(",", "."));
    check(length > 0 && isFinite(length), "Gültige Länge erforderlich.");
    change(
      () => (v.cal[page] = { a: start, b: p, length, factor: length / len }),
    );
    say("Kalibriert mit " + fmt(length));
  } else {
    change(() =>
      v.measures.push({
        a: start,
        b: p,
        page,
        planes: page ? null : structuredClone([v.cut, v.free]),
      }),
    );
    say(fmt(len * (page ? v.cal[page].factor : 1)));
  }
});
canvas.onwheel = (e) => {
  e.preventDefault();
  const k = Math.exp(Math.sign(e.deltaY) * 0.14);
  change(() => {
    if (v.mode === "PDF") v.zoom = Math.min(50, Math.max(0.05, v.zoom / k));
    else v.span = Math.max(0.0001, Math.min(1e8, v.span * k));
  });
};
document.onkeydown = (e) => {
  if (dialog.open) return;
  if (e.key === "Escape") {
    cancel();
    $("aside").classList.remove("visible");
    $("nav").classList.remove("visible");
    $("#search").value = "";
    render();
    say("Abgebrochen");
  }
  if (e.ctrlKey || e.metaKey) {
    if (e.key === "k") {
      e.preventDefault();
      $("#search").focus();
    }
    if (e.key === "z" && !["INPUT", "TEXTAREA"].includes(e.target.tagName)) {
      e.preventDefault();
      $(e.shiftKey ? "#redo" : "#undo").click();
    }
  }
};
window.onbeforeunload = (e) => {
  if (dirty) {
    e.preventDefault();
    e.returnValue = true;
  }
};
let conversation = [],
  turn = 0;
function resetChat() {
  conversation = [];
  $("#chat").textContent = "";
  $("#question").value = "";
  cancel();
}
function answer(frage, antwort, vorschlag) {
  conversation.push({ frage, antwort, vorschlag });
  conversation = conversation.slice(-4);
  $("#chat").textContent = conversation
    .map((x) => "Du · " + x.frage + "\nAstra · " + x.antwort)
    .join("\n\n");
  $("#question").value = "";
  $("#proposal").textContent = antwort;
}
function context(frage) {
  const groups = new Map(),
    q = frage.toLowerCase();
  for (const row of rows) {
    const o = row.B || row.A;
    const k = JSON.stringify([o.art, o.ebene]);
    if (!groups.has(k))
      groups.set(k, { art: o.art, geschoss: o.ebene, anzahl: 0 });
    groups.get(k).anzahl++;
  }
  const rank = (r) =>
    r.id === v.id
      ? 0
      : q.includes(r.id.toLowerCase()) ||
          (r.name && q.includes(r.name.toLowerCase()))
        ? 1
        : visible(r)
          ? 2
          : 3;
  const values = (o) =>
    o ? { breite: o.breite, hoehe: o.hoehe, bruestung: o.bruestung } : null;
  return {
    auswahl: v.id,
    gruppen: [...groups.values()].slice(0, 128),
    anzahl: rows.length,
    objekte: [...rows]
      .sort((a, b) => rank(a) - rank(b))
      .slice(0, 32)
      .map((r) => ({
        id: r.id,
        name: r.name,
        art: (r.B || r.A).art,
        geschoss: (r.B || r.A).ebene,
        status: r.diff,
        A: values(r.A),
        B: values(r.B),
      })),
    masse: "Breite, Höhe, Brüstung in m",
    vergleich: !!(sources[0] && sources[1]),
    staende: sources.slice(0, 2).map((s) => s?.info.revision),
    geschoss: v.floor,
    schnitt: v.cut,
    pdf_seiten: sources[2]?.info.seiten,
    seite: v.page,
    verlauf: conversation,
  };
}
function prepare(t) {
  const a = t.aktion;
  check(
    [
      "vergleich",
      "isolieren",
      "zeigen",
      "ausblenden",
      "grundriss",
      "schnitt",
      "pdf",
      "alles",
    ].includes(a),
  );
  if (a === "pdf") {
    check(
      Number.isInteger(t.seite) &&
        t.seite >= 1 &&
        t.seite <= sources[2]?.info.seiten,
      "Welche vorhandene PDF-Seite möchtest du öffnen?",
    );
    return { t, text: "PDF · Seite " + t.seite };
  }
  if (a === "vergleich")
    check(
      sources[0] && sources[1],
      "Welche zweite Fassung möchtest du öffnen?",
    );
  const hits = rows.filter((r) => {
    const o = r.B || r.A;
    return (
      a === "alles" ||
      ((!t.kennung || r.id === t.kennung) &&
        (!t.art || o.art === t.art) &&
        (!t.geschoss || o.ebene === t.geschoss))
    );
  });
  check(
    hits.length,
    "Keine passenden Bauteile. Welches Geschoss und welche Bauteilart meinst du?",
  );
  check(
    a === "alles" || t.ziel !== "einzeln" || hits.length === 1,
    "Welches dieser Bauteile meinst du? " +
      hits
        .slice(0, 4)
        .map((r) => r.name + " (" + (r.B || r.A).ebene + ")")
        .join(", "),
  );
  let text = [
    a,
    t.art,
    t.geschoss,
    hits.length === 1 ? "1 Bauteil" : hits.length + " Bauteile",
  ]
    .filter(Boolean)
    .join(" · ");
  if (a === "schnitt") {
    check(
      ["X", "Y", "Z"].includes(t.achse) &&
        Number.isFinite(t.wert) &&
        Math.abs(t.wert) < 1e9 &&
        t.einheit === "m",
      "An welcher Position soll ich schneiden?",
    );
    text += "\n" + t.achse + " = " + fmt(t.wert);
  }
  if (a === "vergleich")
    text +=
      "\n" +
      ["Geändert", "Neu", "Entfallen", "Gleich"]
        .map(
          (label) => label + " " + hits.filter((x) => x.diff === label).length,
        )
        .join(" · ");
  if (hits.length === 1) text += "\n" + detail(hits[0]);
  return { t, text, ids: new Set(hits.map((r) => r.id)) };
}
$("#resetChat").onclick = resetChat;
$("#question").oninput = cancel;
$("#question").onkeydown = (e) => {
  if (e.key === "Enter" && !e.shiftKey && !e.isComposing) {
    e.preventDefault();
    $("#ask").click();
  }
};
$("#ask").onclick = run(async () => {
  cancel();
  const frage = $("#question").value.trim(),
    snapshot = JSON.stringify(v),
    step = turn;
  check(user && sources.some(Boolean), "Bitte zuerst eine Quelle öffnen.");
  check(
    frage.length > 0 && frage.length <= 2000,
    "Bitte eine Frage mit höchstens 2000 Zeichen eingeben.",
  );
  check(
    user.ai,
    "Lokales Modell nicht eingerichtet. Die manuelle Bedienung bleibt verfügbar.",
  );
  $("#proposal").textContent = "Lokales Modell arbeitet …";
  $("#ask").disabled = true;
  const stale = () => step !== turn || snapshot !== JSON.stringify(v);
  try {
    await recheckBridge(refs());
    if (stale()) return;
    const t = await api({
      op: "astra",
      frage,
      kontext: context(frage),
      refs: refs(),
      key,
    });
    if (stale()) return;
    if (t.aktion === "offen") {
      answer(frage, t.begruendung, t);
      return;
    }
    try {
      const result = prepare(t);
      answer(frage, t.begruendung + "\n" + result.text, t);
      proposal = result;
      $("#apply").disabled = false;
    } catch (e) {
      answer(frage, e.message, null);
    }
  } catch (e) {
    if (!stale())
      $("#proposal").textContent =
        e.message + " Die manuelle Bedienung bleibt verfügbar.";
  } finally {
    if (step === turn) $("#ask").disabled = false;
  }
});
$("#apply").onclick = run(async () => {
  const current = proposal;
  if (!current) return;
  if (refs().some(Boolean)) {
    await recheckBridge(refs());
    await api({ op: "verify", refs: refs(), key });
  }
  if (current !== proposal) return;
  const { t, ids } = prepare(current.t);
  change(() => {
    const a = t.aktion;
    if (a === "pdf") {
      v.mode = "PDF";
      v.page = t.seite;
      v.pan = [0, 0];
      return;
    }
    v.mode = sources[0] && sources[1] ? "AB" : sources[0] ? "A" : "B";
    if (a === "ausblenden") {
      v.hidden = [...new Set([...v.hidden, ...ids])];
      v.only = "";
      return;
    }
    if (t.ziel !== "gesamt" || a === "alles" || a === "vergleich") {
      v.only = "";
      v.floor = "Alle Geschosse";
      v.diff = "Alle";
      v.id = ids.size === 1 && a !== "alles" ? [...ids][0] : "";
      v.hidden =
        a === "alles" || (a === "zeigen" && ids.size === 1)
          ? []
          : rows.filter((r) => !ids.has(r.id)).map((r) => r.id);
    }
    if (a === "grundriss") {
      v.pitch = Math.PI / 2;
      v.yaw = 0;
    }
    if (a === "schnitt") v.cut["XYZ".indexOf(t.achse)] = t.wert;
    else v.cut = [null, null, null];
    fit(v, items());
  });
});
function restore(view) {
  check(!view?.edits?.length || !refs().some(Boolean));
  const vec = (x, n) =>
    Array.isArray(x) && x.length === n && x.every(Number.isFinite);
  check(
    view &&
      ["A", "B", "AB", "PDF"].includes(view.mode) &&
      vec(view.center, 3) &&
      vec(view.pan, 2) &&
      [view.span, view.zoom, view.pitch, view.yaw].every(Number.isFinite) &&
      view.span > 0 &&
      view.zoom > 0 &&
      view.cut.length === 3 &&
      view.cut.every(positionOK) &&
      (view.free == null || planeOK(view.free)),
  );
  check(
    view.page >= 1 &&
      Number.isInteger(view.page) &&
      view.page <= (sources[2]?.info.seiten || 1) &&
      (view.mode !== "PDF" || sources[2]),
  );
  check(
    Array.isArray(view.hidden) &&
      Array.isArray(view.pairs) &&
      Array.isArray(view.measures) &&
      view.rotation &&
      view.cal &&
      typeof view.title === "string",
  );
  for (const m of view.measures)
    check(
      vec(m.a, m.page ? 2 : 3) &&
        vec(m.b, m.page ? 2 : 3) &&
        (!m.page || view.cal[m.page]?.factor > 0),
    );
  const used = new Set();
  for (const [a, b] of view.pairs) {
    check(
      Object.hasOwn(sources[0].objects, a) &&
        Object.hasOwn(sources[1].objects, b) &&
        !Object.hasOwn(sources[1].objects, a) &&
        !Object.hasOwn(sources[0].objects, b) &&
        !used.has(a) &&
        !used.has(b),
    );
    used.add(a);
    used.add(b);
  }
  resetChat();
  v = view;
  v.free ??= null;
  index();
  history = [];
  future = [];
  dirty = false;
  cancel();
  render();
  say(v.title);
}
$("#save").onclick = run(async () => {
  modal("Ansicht sichern");
  const title = entry("Name", v.title);
  if (refs().some(Boolean)) {
    await recheckBridge(refs());
    check(
      sources.every((x) => !x || x.ref),
      "Für kontrollierte Weitergabe ausschließlich CDE-Quellen verwenden.",
    );
    if (key)
      check(
        (await api({ op: "views" })).some(
          (x) => x.id === key && x.owner === user.person,
        ),
        "Empfangene Ansichten bleiben an die Weitergabe gebunden.",
      );
    const save = async (target) => {
      await recheckBridge(refs());
      check(title.value.trim());
      const out = await api({
        op: "save",
        target,
        refs: refs(),
        view: { ...v, title: title.value },
      });
      dirty = false;
      dialog.close();
      say("Ansicht für 30 Tage hinterlegt · " + out.id);
      render();
    };
    button("Für mich speichern", () => save(user.person));
    if (canShare) {
      node(
        "p",
        "Eine Person erhält die Ansicht im Eingang. Eigene CDE-Rechte bleiben erforderlich. Kein Versand.",
      );
      const target = entry("Persönliche Kennung");
      button("Gezielt weitergeben", () => save(target.value.trim()));
    }
  } else {
    node(
      "p",
      "Die Ansichtsdatei enthält Kameraposition, Messungen, Kennungen und Prüfwerte. Die Originaldateien bleiben separat.",
    );
    button("Ansicht herunterladen", () => {
      check(title.value.trim());
      v.title = title.value;
      const blob = new Blob(
        [
          JSON.stringify({
            schema: "kionov.view-web/1",
            hashes: hashes(),
            view: v,
          }),
        ],
        { type: "application/json" },
      );
      const a = document.createElement("a");
      a.href = URL.createObjectURL(blob);
      a.download = "VIEW-" + v.title + ".json";
      a.click();
      setTimeout(() => URL.revokeObjectURL(a.href), 30000);
      dirty = false;
      dialog.close();
      render();
    });
  }
});
$("#cde").onclick = run(async () => {
  check(!key, "Verknüpfte Ansicht über das Konto schließen.");
  modal("CDE · Freigegebene Ausgaben");
  const project = node("select", "");
  for (const [id, name] of user.projects)
    node("option", name, project).value = id;
  if (!user.projects.length) {
    node("p", "Keine zugänglichen Projekte");
    return;
  }
  const purpose = node("select", "");
  for (const label of ["Ausführung", "Fachprüfung"])
    node("option", label, purpose);
  if (delegated) {
    check(bridge, "CDE-Verbindung fehlt.");
    project.value = String(bridge.id);
    purpose.selectedIndex = bridge.z;
    project.disabled = purpose.disabled = true;
    check(project.value, "Projekt für dieses Konto nicht verfügbar.");
  }
  const list = node("div", "");
  const refresh = run(async () => {
    list.replaceChildren();
    const id = Number(project.value),
      z = purpose.selectedIndex;
    const data = await api({ op: "list", id, z });
    if (delegated) {
      const reg = await bridge.register();
      data.rows = data.rows.filter((row) => authorized(reg, row.ref));
    }
    if (id !== Number(project.value) || z !== purpose.selectedIndex) return;
    canShare = data.share;
    if (!data.rows.length)
      node("p", "Keine freigegebenen PLAN-Ausgaben.", list);
    for (const { ref, current } of data.rows) {
      node(
        "p",
        ref.plan +
          " · " +
          ref.revision +
          " · " +
          ref.datei +
          (current ? "" : " · historisch"),
        list,
      );
      for (const slot of /\.pdf$/i.test(ref.datei)
        ? current
          ? [2]
          : []
        : current
          ? [0, 1]
          : [0])
        button(
          slots[slot],
          () =>
            load(slot, {
              ref,
              name: ref.datei + " · " + ref.revision,
              old: !current,
            }),
          list,
        );
    }
  });
  project.onchange = purpose.onchange = refresh;
  await refresh();
});
async function openView(id) {
  if (!discard()) return;
  const g = generation;
  const data = await api({ op: "open", key: id });
  const next = [];
  for (const [slot, ref] of data.refs.entries()) {
    if (!ref) {
      next.push(null);
      continue;
    }
    const s = {
      ref,
      name: ref.datei + " · " + ref.revision,
      old: !data.current[slot],
    };
    next.push({ ...s, ...(await read(s, slot, 0, data.refs, id)) });
  }
  if (g !== generation) return;
  forget();
  sources = next;
  key = id;
  try {
    restore(data.view);
  } catch (e) {
    forget();
    throw e;
  }
}
const accountAction = ($("#account").onclick = run(async () => {
  if (!user) {
    location.assign("/login");
    return;
  }
  if (delegated) {
    bridge?.lock();
    return;
  }
  modal(user.local ? "Lokaler Arbeitsplatz" : "Persönliches Konto");
  button("Arbeitsfläche leeren", () => {
    if (discard()) forget();
  });
  if (user.local) return;
  node("p", "Meine Kennung · " + user.person);
  button("Abmelden", async () => {
    if (discard()) {
      forget();
      await fetch("/logout", { method: "POST" });
      location.reload();
    }
  });
  node("h3", "Meine Ansichten und Eingang");
  for (const a of await api({ op: "views" })) {
    const mine = a.owner === user.person;
    node(
      "p",
      a.title +
        " · " +
        (mine
          ? a.target === user.person
            ? "Privat"
            : "An " + a.target
          : "Von " + a.owner) +
        " · bis " +
        new Date(a.expires).toLocaleString("de-DE") +
        " · " +
        a.id.slice(0, 8),
    );
    if (a.target === user.person) button("Öffnen", () => openView(a.id));
    if (mine)
      button("Widerrufen", async () => {
        await api({ op: "remove", key: a.id });
        if (key === a.id) forget();
        dialog.close();
        say("Ansicht widerrufen.");
      });
  }
}));
async function verify() {
  if (!user || user.local) return;
  const g = generation;
  try {
    const me = await api({ op: "me" });
    check(user.person === me.person);
    if (g !== generation) return;
    user = me;
    if (refs().some(Boolean)) {
      await recheckBridge(refs());
      const data = await api({ op: "verify", refs: refs(), key });
      if (
        g === generation &&
        sources[0]?.ref &&
        sources[0].old === data.current[0]
      ) {
        sources[0].old = !data.current[0];
        render();
      }
    }
  } catch (e) {
    if (g === generation) {
      if (delegated) {
        bridge?.lock();
        return;
      }
      forget();
      user = null;
      login();
      say(e.message);
    }
  }
}
function login() {
  $("#open").textContent = "Persönlich anmelden";
  $("#intro").textContent = "Mit deinem KIONOV-Konto fortfahren.";
  $("#account").textContent = "Anmelden";
  $("#cde").disabled = true;
}
document.body.classList.toggle(
  "grat",
  new URLSearchParams(location.search).has("grat"),
);
render();
async function enter() {
  try {
    if (delegated) check(bridge);
    const identity = await api({ op: "me" });
    if (delegated) check(bridge);
    user = identity;
    $("#open").textContent = delegated ? "Freigaben öffnen" : "Datei öffnen";
    $("#account").onclick = accountAction;
    $("#account").textContent = delegated ? "Trennen" : "Konto";
    if (delegated) {
      $("#open").onclick = () => $("#cde").click();
      $("#restore").disabled = true;
      $("#cde").disabled = false;
    }
    $("#cde").disabled = user.local;
    $("#model").textContent = user.ai
      ? "Lokale KI · Vorschlag prüfen und bei Bedarf im Gespräch korrigieren."
      : "Lokales Modell nicht eingerichtet. Vergleich und manuelle Werkzeuge bleiben verfügbar.";
    $("#intro").textContent =
      "IFC, PLAN und PDF · Verarbeitung " +
      (user.local ? "auf diesem Gerät" : "auf dem VIEW-Server");
    say(
      user.local
        ? "Lokaler Betrieb · keine CDE-Sitzung"
        : "Persönlich angemeldet · jede gewählte Datei wird an VIEW übertragen.",
    );
    if (delegated) $("#cde").click();
    setInterval(verify, 15000);
    window.addEventListener("focus", verify);
    window.addEventListener("pageshow", verify);
  } catch {
    login();
    say("Anmeldung erforderlich.");
  }
}
if (delegated) {
  try {
    bridge = await connectView({
      cdeOrigin: "https://cde.kionov.com",
      viewOrigin: "https://view.kionov.com",
      onLock() {
        bridge = null;
        forget();
        user = null;
        login();
        $("#open").disabled = $("#account").disabled = true;
        say("CDE-Zugang beendet. Erneut aus CDE öffnen.");
      },
    });
    await enter();
    if (!user && bridge) {
      $("#open").onclick = $("#account").onclick = () => {
        window.open("/login", "_blank", "noopener");
        $("#open").textContent = "Anmeldung prüfen";
        $("#open").onclick = enter;
      };
      say("VIEW im neuen Tab anmelden und hier die Anmeldung prüfen.");
    }
  } catch (e) {
    say(e.message);
  }
} else await enter();
