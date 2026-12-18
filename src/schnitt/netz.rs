//! Check each solid separately before constructing any area. A shared point
//! is manifold only when the incident faces form one connected fan.
use super::*;
const MULTI: &str = "Nicht mannigfaltige Kante · mehr als zwei Flächen";
const PINCH: &str = "Nicht mannigfaltiger Eckpunkt · getrennte Flächenfächer";
const CROSS: &str = "Selbstüberschneidung oder überlappende Dreiecke";
const FLAT: &str = "Entartetes Dreieck oder Geometrie unterhalb der Auflösung";
const LIMIT: &str = "Prüfgrenze für Netzkomplexität erreicht";
type Check<T> = Result<T, &'static str>;
type Edge = (Key, Key);
type Links = BTreeMap<Key, Vec<(usize, usize)>>;

fn connect(links: &mut Links, (a, b): Edge, i: usize, j: usize) -> Check<()> {
    if i == j {
        return Err(FLAT);
    }
    for k in [a, b] {
        links.entry(k).or_default().push((i, j))
    }
    Ok(())
}
fn topology(faces: &[Triangle]) -> Check<usize> {
    let mut edges = BTreeMap::<Edge, Vec<usize>>::new();
    let mut unique = BTreeSet::new();
    for (i, &f) in faces.iter().enumerate() {
        if f.iter().flatten().any(|v| !v.is_finite() || v.abs() >= 1e9) {
            return Err("Ungültige Modellkoordinaten");
        }
        let mut keys = f.map(key);
        keys.sort();
        let [a, b, c] = keys;
        if a == b || b == c || between(a, b, c) || between(a, c, b) || between(b, c, a) {
            return Err(FLAT);
        }
        if !unique.insert(keys) {
            return Err("Doppelte Dreiecke · Hülle nicht eindeutig");
        }
        for e in [(a, b), (b, c), (a, c)] {
            let owners = edges.entry(e).or_default();
            owners.push(i);
            if owners.len() > 2 {
                return Err(MULTI);
            }
        }
    }
    let mut links = Links::new();
    let mut pending = BTreeMap::new();
    let mut nodes = BTreeMap::<Key, BTreeSet<Key>>::new();
    for (edge @ (a, b), ids) in edges {
        if ids.len() == 2 {
            connect(&mut links, edge, ids[0], ids[1])?
        } else {
            pending.insert(edge, ids[0]);
            nodes.entry(a).or_default().insert(b);
            nodes.entry(b).or_default().insert(a);
        }
    }
    // A cap can subdivide a side edge. Match the common interval and
    // assign the remaining interval to the face with the longer edge.
    while let Some((&(a, b), _)) = pending.first_key_value() {
        let Some(&c) = nodes[&a]
            .iter()
            .find(|&&c| c != b && (between(a, b, c) || between(a, c, b)))
        else {
            return Err(OPEN);
        };
        let (short, long) = if dist(point(a), point(b)) < dist(point(a), point(c)) {
            (b, c)
        } else {
            (c, b)
        };
        let i = pending.remove(&ordered(a, short)).ok_or(OPEN)?;
        let j = pending.remove(&ordered(a, long)).ok_or(OPEN)?;
        connect(&mut links, (a, short), i, j)?;
        for end in [b, c] {
            nodes.get_mut(&a).unwrap().remove(&end);
            nodes.get_mut(&end).unwrap().remove(&a);
        }
        let edge = ordered(b, c);
        if let Some(k) = pending.remove(&edge) {
            connect(&mut links, edge, j, k)?;
            nodes.get_mut(&b).unwrap().remove(&c);
            nodes.get_mut(&c).unwrap().remove(&b);
        } else {
            pending.insert(edge, j);
            nodes.entry(b).or_default().insert(c);
            nodes.entry(c).or_default().insert(b);
        }
    }
    let mut neighbours = vec![vec![]; faces.len()];
    for pairs in links.values() {
        let mut fan = BTreeMap::<usize, Vec<usize>>::new();
        for &(i, j) in pairs {
            fan.entry(i).or_default().push(j);
            fan.entry(j).or_default().push(i);
            neighbours[i].push(j);
            neighbours[j].push(i);
        }
        if fan.values().any(|x| x.len() != 2) {
            return Err(PINCH);
        }
        let mut stack = vec![pairs[0].0];
        while let Some(i) = stack.pop() {
            if let Some(row) = fan.remove(&i) {
                stack.extend(row)
            }
        }
        if !fan.is_empty() {
            return Err(PINCH);
        }
    }
    let mut shells = 0;
    let mut seen = vec![false; faces.len()];
    for start in 0..faces.len() {
        if seen[start] {
            continue;
        }
        shells += 1;
        let mut stack = vec![start];
        while let Some(i) = stack.pop() {
            if std::mem::replace(&mut seen[i], true) {
                continue;
            }
            stack.extend(neighbours[i].iter().copied())
        }
    }
    Ok(shells)
}
fn normal(f: Triangle) -> P {
    cross(sub(f[1], f[0]), sub(f[2], f[0]))
}
fn oriented(f: Triangle) -> Check<P> {
    let n = normal(f);
    let len = norm(n);
    if len <= EPS * EPS {
        return Err(FLAT);
    }
    Ok(n.map(|x| x / len))
}
const T: f64 = 1e-8;
fn sides(f: Triangle, o: P, n: P) -> [f64; 3] {
    f.map(|p| dot(sub(p, o), n))
}
fn positive(d: P) -> bool {
    d.iter().all(|v| *v > T) || d.iter().all(|v| *v < -T)
}
fn crosses(d: P) -> bool {
    d.iter().any(|v| *v > T) && d.iter().any(|v| *v < -T)
}
fn interval(f: Triangle, d: P, axis: P, o: P) -> [f64; 2] {
    let mut range = [f64::INFINITY, f64::NEG_INFINITY];
    let mut add = |p: P| {
        let v = dot(sub(p, o), axis);
        range[0] = range[0].min(v);
        range[1] = range[1].max(v)
    };
    for i in 0..3 {
        let j = (i + 1) % 3;
        if d[i].abs() <= T {
            add(f[i])
        } else if d[i] * d[j] < 0. {
            add(mix(f[i], f[j], d[i] / (d[i] - d[j])))
        }
    }
    range
}
fn overlap(a: Triangle, b: Triangle, na: P, nb: P) -> bool {
    let da = sides(a, b[0], nb);
    let db = sides(b, a[0], na);
    if positive(da) || positive(db) {
        return false;
    }
    let line = cross(na, nb);
    let len = norm(line);
    if len < 1e-10 || da.iter().chain(db.iter()).all(|v| v.abs() <= T) {
        // Coplanar SAT. Boundary-only contact at a common edge is allowed.
        for (f, g) in [(a, b), (b, a)] {
            for i in 0..3 {
                let edge = sub(f[(i + 1) % 3], f[i]);
                let n = cross(normal(f), edge);
                let limit = T * norm(n);
                if sides(g, f[i], n).iter().all(|&d| d <= limit) {
                    return false;
                }
            }
        }
        return true;
    }
    if !crosses(da) && !crosses(db) {
        return false;
    }
    let dir = line.map(|v| v / len);
    let x = interval(a, da, dir, a[0]);
    let y = interval(b, db, dir, a[0]);
    x[1].min(y[1]) - x[0].max(y[0]) > T
}
pub(super) fn check(faces: &[Triangle]) -> Check<usize> {
    if faces.len() > 500_000 {
        return Err(LIMIT);
    }
    let shells = topology(faces)?;
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    let mut bounds = Vec::with_capacity(faces.len());
    for (i, &f) in faces.iter().enumerate() {
        let n = oriented(f)?;
        let mut a = f[0];
        let mut b = f[0];
        for p in f {
            for k in 0..3 {
                a[k] = a[k].min(p[k]);
                b[k] = b[k].max(p[k]);
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k])
            }
        }
        bounds.push((a, b, i, n))
    }
    let axis = (0..3)
        .max_by(|&a, &b| (hi[a] - lo[a]).total_cmp(&(hi[b] - lo[b])))
        .unwrap();
    bounds.sort_by(|x, y| x.0[axis].total_cmp(&y.0[axis]));
    let mut budget = 30_000_000usize;
    for (at, &(a, b, i, n)) in bounds.iter().enumerate() {
        for &(c, d, j, m) in &bounds[at + 1..] {
            if c[axis] > b[axis] + T {
                break;
            }
            budget = budget.checked_sub(1).ok_or(LIMIT)?;
            if (0..3).any(|k| c[k] > b[k] + T || a[k] > d[k] + T) {
                continue;
            }
            if overlap(faces[i], faces[j], n, m) {
                return Err(CROSS);
            }
        }
    }
    Ok(shells)
}
