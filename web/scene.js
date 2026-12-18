const sameCut = (m, v) =>
  !m.planes || JSON.stringify(m.planes) === JSON.stringify([v.cut, v.free]);
// Coordinates stay in project metres. Only projection subtracts the camera centre.
const mix = (a, b, t) => a.map((v, i) => v + (b[i] - v) * t);
export const distance = (a, b) => Math.hypot(...a.map((v, i) => v - b[i]));
function clip(poly, cuts, line = false) {
  for (let i = 0; i < cuts.length && poly.length; i++) {
    const h = cuts[i];
    if (h === null) continue;
    const out = [];
    for (let j = 0; j < poly.length; j++) {
      const a = poly[j],
        b = poly[(j + 1) % poly.length];
      const side = (p) =>
        i < 3 ? p[i] - h : h[0] * p[0] + h[1] * p[1] + h[2] * p[2] - h[3];
      const da = side(a),
        db = side(b);
      if (da <= 1e-9) out.push(a);
      if ((!line || !j) && da <= 1e-9 !== db <= 1e-9)
        out.push(mix(a, b, Math.max(0, Math.min(1, da / (da - db)))));
    }
    poly = out;
  }
  return poly;
}
export function fit(v, items) {
  let lo = [Infinity, Infinity, Infinity],
    hi = lo.map((x) => -x);
  for (const { o } of items)
    for (const edge of o.kanten)
      for (const p of edge)
        for (let i = 0; i < 3; i++) {
          lo[i] = Math.min(lo[i], p[i]);
          hi[i] = Math.max(hi[i], p[i]);
        }
  if (isFinite(lo[0])) {
    v.center = mix(lo, hi, 0.5);
    v.span = Math.max(0.001, distance(lo, hi) * 1.12);
  }
  v.pan = [0, 0];
}
const colors = {
  A: [230, 142, 69],
  B: [41, 172, 174],
  same: [192, 204, 217],
  selected: [0, 162, 183],
};
export function draw(canvas, v, items, pdf, start) {
  const planes = [...v.cut];
  if (v.free) {
    const [x, y, z, h] = v.free,
      len = Math.hypot(x, y, z);
    planes.push([x / len, y / len, z / len, h]);
  }
  const ctx = canvas.getContext("2d"),
    w = (canvas.width = canvas.clientWidth),
    h = (canvas.height = canvas.clientHeight);
  if (!w || !h) return {};
  const cx = w / 2 + v.pan[0] * w,
    cy = h / 2 + v.pan[1] * h;
  const ca = Math.cos(v.yaw),
    sa = Math.sin(v.yaw),
    ce = Math.cos(v.pitch),
    se = Math.sin(v.pitch);
  const scale = Math.min(w, h) / v.span;
  const project = (p) => {
    const x = p[0] - v.center[0],
      y = p[1] - v.center[1],
      z = p[2] - v.center[2],
      d = x * sa + y * ca;
    return [
      cx + scale * (x * ca - y * sa),
      cy - scale * (d * se + z * ce),
      scale * (z * se - d * ce),
    ];
  };
  let screen = project,
    pick,
    point;
  if (v.mode === "PDF") {
    if (!pdf) return {};
    const a = ((v.rotation[v.page] || 0) * Math.PI) / 2,
      c = Math.cos(a),
      s = Math.sin(a);
    const k =
      0.94 *
      v.zoom *
      Math.min(
        w /
          (s ? Math.abs(s) * pdf.height + Math.abs(c) * pdf.width : pdf.width),
        h / (Math.abs(s) * pdf.width + Math.abs(c) * pdf.height),
      );
    ctx.save();
    ctx.translate(cx, cy);
    ctx.rotate(a);
    ctx.scale(k, k);
    ctx.drawImage(pdf, -pdf.width / 2, -pdf.height / 2);
    ctx.restore();
    screen = ([x, y]) => [
      cx + k * (c * (x - pdf.width / 2) - s * (y - pdf.height / 2)),
      cy + k * (s * (x - pdf.width / 2) + c * (y - pdf.height / 2)),
    ];
    point = (x, y) => {
      const p = [
        pdf.width / 2 + ((x - cx) * c + (y - cy) * s) / k,
        pdf.height / 2 + ((y - cy) * c - (x - cx) * s) / k,
      ];
      if (p[0] >= 0 && p[1] >= 0 && p[0] <= pdf.width && p[1] <= pdf.height)
        return p;
    };
  } else {
    const img = ctx.createImageData(w, h),
      pixels = img.data,
      z = new Float64Array(w * h).fill(-Infinity),
      ids = new Int32Array(w * h).fill(-1);
    function triangle([x, y, d], [u, t, e], [a, b, f], rgb, id) {
      const det = (u - x) * (b - y) - (a - x) * (t - y);
      if (Math.abs(det) < 0.001) return;
      const shade =
        0.68 +
        (0.32 * Math.abs(det)) /
          Math.hypot(
            det,
            (u - x) * (f - d) - (a - x) * (e - d),
            (t - y) * (f - d) - (b - y) * (e - d),
          );
      const xmax = Math.min(w - 1, Math.floor(Math.max(x, u, a))),
        ymax = Math.min(h - 1, Math.floor(Math.max(y, t, b)));
      for (let j = Math.max(0, Math.ceil(Math.min(y, t, b))); j <= ymax; j++)
        for (
          let i = Math.max(0, Math.ceil(Math.min(x, u, a)));
          i <= xmax;
          i++
        ) {
          const m = ((i - x) * (b - y) - (j - y) * (a - x)) / det,
            n = ((j - y) * (u - x) - (i - x) * (t - y)) / det;
          if (m < 0 || n < 0 || m + n > 1) continue;
          const depth = d + m * (e - d) + n * (f - d),
            idx = j * w + i;
          if (depth < z[idx]) continue;
          z[idx] = depth;
          ids[idx] = id;
          for (let l = 0; l < 3; l++) pixels[idx * 4 + l] = rgb[l] * shade;
          pixels[idx * 4 + 3] = 255;
        }
    }
    items.forEach(({ id, o, color }, index) => {
      for (const face of o.flaechen) {
        const p = clip(face, planes).map(project);
        for (let i = 2; i < p.length; i++)
          triangle(
            p[0],
            p[i - 1],
            p[i],
            colors[id === v.id ? "selected" : color],
            index,
          );
      }
    });
    items.forEach(({ id, caps }, index) => {
      for (const s of caps)
        for (const f of s.triangles) {
          const [a, b, c] = f.map(project);
          triangle(
            a,
            b,
            c,
            id === v.id ? [255, 185, 69] : [243, 145, 55],
            index,
          );
        }
    });
    const edges = [];
    items.forEach(({ id, o, caps }, index) => {
      const outlines = caps.flatMap((s) =>
        s.rings.flatMap((r) =>
          r.points.map((p, i) => [p, r.points[(i + 1) % r.points.length]]),
        ),
      );
      for (const [edgeIndex, edge] of (outlines.length
        ? [...o.kanten, ...outlines]
        : o.kanten
      ).entries()) {
        const [p, q] = clip(edge, planes, true);
        if (!p || !q) continue;
        const a = project(p),
          b = project(q),
          dx = b[0] - a[0],
          dy = b[1] - a[1];
        const len = Math.max(
          1,
          Math.ceil(Math.max(Math.abs(dx), Math.abs(dy))),
        );
        let low = 0,
          high = 1;
        for (const [x, delta, size] of [
          [a[0], dx, w],
          [a[1], dy, h],
        ]) {
          if (delta) {
            const u = -x / delta,
              t = (size - x) / delta;
            low = Math.max(low, Math.min(u, t));
            high = Math.min(high, Math.max(u, t));
          }
        }
        if (low > high || !Number.isFinite(len)) continue;
        edges.push({ a, b, p, q, id });
        const steps = Math.min(
          w + h + 2,
          Math.max(1, Math.ceil((high - low) * len)),
        );
        for (let j = 0; j <= steps; j++) {
          const t = low + ((high - low) * j) / steps,
            x = Math.round(a[0] + t * dx),
            y = Math.round(a[1] + t * dy),
            i = y * w + x;
          if (
            x < 0 ||
            x >= w ||
            y < 0 ||
            y >= h ||
            a[2] + t * (b[2] - a[2]) < z[i] - 1.5
          )
            continue;
          pixels.set(
            edgeIndex >= o.kanten.length
              ? [138, 52, 10, 255]
              : id === v.id
                ? [0, 86, 99, 255]
                : [66, 88, 107, 255],
            4 * i,
          );
          ids[i] = index;
        }
      }
    });
    ctx.putImageData(img, 0, 0);
    const snap = (x, y) => {
      let best = 12,
        result;
      for (const { a, b, p, q, id } of edges) {
        const dx = b[0] - a[0],
          dy = b[1] - a[1];
        let t = Math.max(
          0,
          Math.min(
            1,
            ((x - a[0]) * dx + (y - a[1]) * dy) / (dx * dx + dy * dy || 1),
          ),
        );
        for (const u of [0, 1, t]) {
          const [i, j, d] = mix(a, b, u),
            dist = Math.hypot(x - i, y - j) + (u === 0 || u === 1 ? 0 : 4);
          if (dist < best && d >= z[Math.round(j) * w + Math.round(i)] - 1.6) {
            best = dist;
            result = { id, p: mix(p, q, u) };
          }
        }
      }
      return result;
    };
    pick = (x, y) =>
      items[ids[Math.round(y) * w + Math.round(x)]]?.id || snap(x, y)?.id;
    point = (x, y) => snap(x, y)?.p;
  }
  ctx.font = "600 13px Inter";
  ctx.lineWidth = 2;
  for (const m of v.measures) {
    if (m.page !== (v.mode === "PDF" ? v.page : 0)) continue;
    if (
      !m.page &&
      (!sameCut(m, v) || clip([m.a, m.b], planes, true).length !== 2)
    )
      continue;
    const [x, y] = screen(m.a),
      [u, t] = screen(m.b);
    ctx.strokeStyle = "#c55615";
    ctx.beginPath();
    ctx.moveTo(x, y);
    ctx.lineTo(u, t);
    ctx.stroke();
    const label =
      (distance(m.a, m.b) * (m.page ? v.cal[m.page].factor : 1)).toFixed(3) +
      " m";
    const width = ctx.measureText(label).width + 14;
    ctx.fillStyle = "#102136";
    ctx.fillRect((x + u - width) / 2, (y + t) / 2 - 12, width, 23);
    ctx.fillStyle = "white";
    ctx.fillText(label, (x + u - width) / 2 + 7, (y + t) / 2 + 4);
  }
  if (start) {
    const [x, y] = screen(start);
    ctx.fillStyle = "#ec650e";
    ctx.beginPath();
    ctx.arc(x, y, 5, 0, 7);
    ctx.fill();
  }
  return { pick, point };
}
