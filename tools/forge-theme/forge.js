// The forge itself: height maps of iron, brass and embers, lit into PNGs. One light (top left), a weak ember bounce
// from below. Every shape and texture is made here from numbers: nothing is taken from a game or a picture.
// Coordinates are pixels of a 1280x960 screen at a UI scale of 150%; the pictures come out at OUT_SCALE times that.
const fs = require("fs"),
  zlib = require("zlib"),
  path = require("path");
// S: samples a pixel, each way
const OUT_SCALE = 2,
  S = 6,
  D = S / OUT_SCALE,
  P = 128,
  OUT = path.join(__dirname, "../../lib/renderer/src/theme/forge");
const F = (n) => new Float32Array(n);
function mul(a) {
  return () => {
    a |= 0;
    a = (a + 0x6d2b79f5) | 0;
    let t = Math.imul(a ^ (a >>> 15), 1 | a);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}
function blur1(a, w, h, s, dir, wrap) {
  if (s <= 0.01) return a;
  const r = Math.ceil(s * 3),
    k = [];
  let t = 0;
  for (let i = -r; i <= r; i++) {
    const v = Math.exp((-i * i) / (2 * s * s));
    k.push(v);
    t += v;
  }
  const o = F(a.length),
    n = dir ? h : w,
    m = dir ? w : h,
    st = dir ? w : 1,
    ot = dir ? 1 : w,
    line = F(n + 2 * r);
  for (let j = 0; j < m; j++) {
    const b = j * ot;
    for (let i = -r; i < n + r; i++) {
      let q = i;
      if (wrap) q = ((i % n) + n) % n;
      else q = i < 0 ? 0 : i >= n ? n - 1 : i;
      line[i + r] = a[b + q * st];
    }
    for (let i = 0; i < n; i++) {
      let v = 0;
      for (let q = 0; q <= 2 * r; q++) v += line[i + q] * k[q];
      o[b + i * st] = v / t;
    }
  }
  return o;
}
function box1(a, w, h, r, dir) {
  const n = dir ? h : w,
    m = dir ? w : h,
    st = dir ? w : 1,
    ot = dir ? 1 : w,
    o = F(a.length),
    d = 2 * r + 1;
  for (let j = 0; j < m; j++) {
    const b = j * ot,
      g = (i) => a[b + (i < 0 ? 0 : i >= n ? n - 1 : i) * st];
    let v = 0;
    for (let i = -r; i <= r; i++) v += g(i);
    for (let i = 0; i < n; i++) {
      o[b + i * st] = v / d;
      v += g(i + r + 1) - g(i - r);
    }
  }
  return o;
}
function G(a, w, h, s, wrap) {
  if (!wrap && s > 4) {
    const r = Math.max(1, Math.round((Math.sqrt(4 * s * s + 1) - 1) / 2));
    for (let i = 0; i < 3; i++) {
      a = box1(a, w, h, r, 0);
      a = box1(a, w, h, r, 1);
    }
    return a;
  }
  return blur1(blur1(a, w, h, s, 0, wrap), w, h, s, 1, wrap);
}
function edt(m, w, h) {
  // distance to the outside, px
  const I = 1e12,
    f = new Float64Array(w * h);
  for (let i = 0; i < w * h; i++) f[i] = m[i] ? I : 0;
  const one = (n, get, set) => {
    const v = new Int32Array(n + 2),
      z = new Float64Array(n + 3),
      q = new Float64Array(n + 2);
    q[0] = 0;
    q[n + 1] = 0;
    for (let i = 0; i < n; i++) q[i + 1] = get(i);
    const N = n + 2;
    let k = 0;
    v[0] = 0;
    z[0] = -I;
    z[1] = I;
    for (let i = 1; i < N; i++) {
      let s;
      do {
        const p = v[k];
        s = (q[i] + i * i - (q[p] + p * p)) / (2 * i - 2 * p);
      } while (s <= z[k] && --k > -1);
      k++;
      v[k] = i;
      z[k] = s;
      z[k + 1] = I;
    }
    k = 0;
    for (let i = 0; i < N; i++) {
      while (z[k + 1] < i) k++;
      if (i > 0 && i <= n) {
        const p = v[k];
        set(i - 1, (i - p) * (i - p) + q[p]);
      }
    }
  };
  for (let x = 0; x < w; x++)
    one(
      h,
      (i) => f[i * w + x],
      (i, v) => (f[i * w + x] = v),
    );
  for (let y = 0; y < h; y++)
    one(
      w,
      (i) => f[y * w + i],
      (i, v) => (f[y * w + i] = v),
    );
  const o = F(w * h);
  for (let i = 0; i < w * h; i++) o[i] = Math.sqrt(f[i]);
  return o;
}
const PN = P * S;
function fnoise(sig, seed, sx) {
  const R = mul(seed),
    a = F(PN * PN);
  for (let i = 0; i < a.length; i++) a[i] = R() + R() + R() - 1.5;
  let b = blur1(blur1(a, PN, PN, (sx || sig) * S, 0, 1), PN, PN, sig * S, 1, 1),
    t = 0;
  for (const v of b) t += v * v;
  t = Math.sqrt(t / b.length);
  return b.map((v) => v / t);
}
function pts(r, seed) {
  const R = mul(seed),
    p = [];
  for (let i = 0; i < 9000; i++) {
    const x = R() * P,
      y = R() * P;
    if (
      p.every((o) => {
        let a = Math.abs(o[0] - x),
          b = Math.abs(o[1] - y);
        a = Math.min(a, P - a);
        b = Math.min(b, P - b);
        return a * a + b * b > r * r * 1.5;
      })
    )
      p.push([x, y]);
  }
  return p;
}
function cells(r, seed, second) {
  const p = pts(r, seed),
    a = F(PN * PN);
  for (let j = 0; j < PN; j++)
    for (let i = 0; i < PN; i++) {
      const x = i / S,
        y = j / S;
      let d = 1e9,
        e = 1e9;
      for (const o of p) {
        let q = Math.abs(o[0] - x),
          b = Math.abs(o[1] - y);
        q = Math.min(q, P - q);
        b = Math.min(b, P - b);
        const v = q * q + b * b;
        if (v < d) {
          e = d;
          d = v;
        } else if (v < e) e = v;
      }
      a[j * PN + i] = second ? (Math.sqrt(e) - Math.sqrt(d)) / r : Math.min(d / (r * r), 1.2);
    }
  return a;
}
const NO = {
  fine: fnoise(0.4, 1),
  mid: fnoise(3, 2),
  big: fnoise(13, 3),
  scr: fnoise(0.3, 4, 8),
  ham: cells(8, 5),
  hams: cells(4.6, 6),
};
const nz = (k, x, y) => NO[k][(y % PN) * PN + (x % PN)];
const M = {
  iron: { a: [50, 47, 46], s: [205, 196, 188], k: 0.55, g: 16, h: 0.6, hk: "ham", r: 0.07 },
  dark: { a: [27, 25, 25], s: [120, 112, 106], k: 0.32, g: 12, h: 0.5, hk: "ham", r: 0.07 },
  steel: { a: [112, 107, 102], s: [255, 244, 232], k: 0.8, g: 22, h: 0.35, hk: "hams", r: 0.05 },
  brass: { a: [140, 84, 34], s: [255, 212, 138], k: 0.85, g: 18, h: 0.65, hk: "hams", r: 0.04 },
  copper: { a: [146, 66, 34], s: [255, 186, 136], k: 0.8, g: 16, h: 0.8, hk: "hams", r: 0.04 },
  hot: { a: [122, 40, 14], s: [255, 170, 80], k: 0.32, g: 12, h: 0.35, hk: "ham", r: 0.02 },
  plate: { a: [28, 26, 26], s: [96, 90, 86], k: 0.2, g: 9, h: 0.5, hk: "ham", r: 0.025 },
};
class C {
  constructor(w, h) {
    this.w = w;
    this.h = h;
    const W = (this.W = w * S),
      H = (this.Hh = h * S),
      n = W * H;
    this.H = F(n);
    this.A = F(n);
    this.al = [F(n), F(n), F(n)];
    this.sp = [F(n), F(n), F(n)];
    this.ks = F(n);
    this.gl = F(n).fill(10);
    this.E = [F(n), F(n), F(n)];
    this.hasE = false;
  }
  poly(...ps) {
    const m = new Uint8Array(this.W * this.Hh);
    for (const p of ps) {
      let y0 = 1e9,
        y1 = -1e9;
      for (const [, y] of p) {
        y0 = Math.min(y0, y);
        y1 = Math.max(y1, y);
      }
      for (let j = Math.max(0, Math.floor(y0 * S)); j < Math.min(this.Hh, Math.ceil(y1 * S) + 1); j++) {
        const y = (j + 0.5) / S,
          xs = [];
        for (let i = 0; i < p.length; i++) {
          const a = p[i],
            b = p[(i + 1) % p.length];
          if (a[1] <= y !== b[1] <= y) xs.push(a[0] + ((y - a[1]) / (b[1] - a[1])) * (b[0] - a[0]));
        }
        xs.sort((a, b) => a - b);
        for (let i = 0; i + 1 < xs.length; i += 2)
          for (let x = Math.max(0, Math.ceil(xs[i] * S - 0.5)); x < Math.min(this.W, xs[i + 1] * S - 0.5); x++)
            m[j * this.W + x] = 1;
      }
    }
    return m;
  }
  fn(f) {
    const m = new Uint8Array(this.W * this.Hh);
    for (let j = 0, i = 0; j < this.Hh; j++)
      for (let x = 0; x < this.W; x++, i++) if (f((x + 0.5) / S, (j + 0.5) / S)) m[i] = 1;
    return m;
  }
  circ(x, y, r) {
    return this.fn((a, b) => (a - x) ** 2 + (b - y) ** 2 < r * r);
  }
  ring(x, y, r, q) {
    return this.fn((a, b) => {
      const d = (a - x) ** 2 + (b - y) ** 2;
      return d < r * r && d >= q * q;
    });
  }
  and(a, b) {
    return a.map((v, i) => (v && b[i] ? 1 : 0));
  }
  not(a, b) {
    return a.map((v, i) => (v && !b[i] ? 1 : 0));
  }
  or(a, b) {
    return a.map((v, i) => (v || b[i] ? 1 : 0));
  }
  put(m, mat, hf, tint = 1) {
    const q = M[mat],
      hk = q.hk;
    for (let j = 0, i = 0; j < this.Hh; j++)
      for (let x = 0; x < this.W; x++, i++)
        if (m[i]) {
          const s = nz("scr", x, j),
            f = nz("fine", x, j);
          this.H[i] = hf(i, (x + 0.5) / S, (j + 0.5) / S) + q.h * nz(hk, x, j) + q.r * (0.4 * f + 0.6 * s);
          this.A[i] = 1;
          const v =
            (1 +
              0.05 * nz("mid", x, j) +
              0.07 * nz("big", x, j) +
              (mat === "plate" || mat === "hot" ? 0.012 : 0.045) * s) *
            tint;
          for (let c = 0; c < 3; c++) {
            this.al[c][i] = q.a[c] * v;
            this.sp[c][i] = q.s[c];
            this.E[c][i] = 0;
          }
          this.ks[i] = q.k;
          this.gl[i] = q.g;
        }
  }
  lay(m, mat, z = 0, bw = 3, bh = 2.5, tint = 1, prof = "lin") {
    const d = edt(m, this.W, this.Hh);
    this.put(
      m,
      mat,
      (i) => {
        let t = Math.min(d[i] / S / bw, 1);
        if (prof === "round") t = Math.sqrt(1 - (1 - t) * (1 - t));
        return z + bh * t;
      },
      tint,
    );
  }
  cut(m, dep, bw = 1.5, dk = 1) {
    const d = edt(m, this.W, this.Hh);
    for (let i = 0; i < m.length; i++)
      if (m[i]) {
        const t = Math.min(d[i] / S / bw, 1);
        this.H[i] -= dep * t;
        if (dk !== 1) for (let c = 0; c < 3; c++) this.al[c][i] *= dk;
      }
  }
  ember(m, { dep = 4, pow = 1, hot = [255, 214, 120], mid = [255, 106, 20], low = [140, 24, 4] } = {}) {
    this.hasE = true;
    const d = edt(m, this.W, this.Hh);
    let mx = 0;
    for (const v of d) mx = Math.max(mx, v);
    for (let j = 0, i = 0; j < this.Hh; j++)
      for (let x = 0; x < this.W; x++, i++)
        if (m[i]) {
          let t = Math.pow(d[i] / mx, 0.7) * (0.74 + 0.26 * nz("big", x, j) + 0.12 * nz("mid", x, j)) * pow;
          t = Math.max(0, Math.min(1.1, t));
          for (let c = 0; c < 3; c++) {
            this.E[c][i] =
              t < 0.55 ? low[c] + ((mid[c] - low[c]) * t) / 0.55 : mid[c] + ((hot[c] - mid[c]) * (t - 0.55)) / 0.55;
            this.al[c][i] = 8;
          }
          this.H[i] -= dep;
          this.A[i] = 1;
          this.ks[i] = 0;
        }
  }
  at(x, y) {
    return this.H[
      Math.min(this.Hh - 1, Math.max(0, Math.round(y * S))) * this.W +
        Math.min(this.W - 1, Math.max(0, Math.round(x * S)))
    ];
  }
  rivet(x, y, r = 4.5, mat = "steel") {
    const b = this.at(x, y),
      s = this.circ(x, y, r + 1.6);
    for (let i = 0; i < s.length; i++)
      if (s[i]) {
        this.H[i] -= 1.4;
        for (let c = 0; c < 3; c++) this.al[c][i] *= 0.5;
      }
    this.put(
      this.circ(x, y, r),
      mat,
      (i, a, c) => b - 0.4 + r * 0.8 * Math.sqrt(Math.max(0, 1 - ((a - x) ** 2 + (c - y) ** 2) / (r * r))),
    );
  }
  bolt(x, y, r, mat = "steel", rot = 0.25) {
    const z = this.at(x, y);
    this.lay(this.circ(x, y, r * 1.42), "dark", z - 1.5, 2, 2.2);
    this.lay(this.poly(ngon(x, y, r, 6, rot)), mat, z + 0.4, r * 0.28, 3);
    this.lay(this.circ(x, y, r * 0.5), mat, z + 2, 1.6, -1.6, 0.8);
  }
  render(name, { shadow = 0, bloom = 1, sa = 0.8, warm = 1 } = {}) {
    const W = this.W,
      Hh = this.Hh,
      n = W * Hh,
      H = this.H,
      Hs = G(H, W, Hh, 0.3 * S),
      g1 = G(H, W, Hh, 2.2 * S),
      g2 = G(H, W, Hh, 7 * S),
      gw = G(H, W, Hh, 0.9 * S);
    let L = [-0.52, -0.66, 0.62],
      l = Math.hypot(...L);
    L = L.map((v) => v / l);
    let V = [L[0], L[1], L[2] + 1];
    l = Math.hypot(...V);
    V = V.map((v) => v / l);
    let sh = F(n);
    for (let t = 1; t <= 8; t++) {
      const o = Math.round(t * S * 0.9);
      for (let y = o; y < Hh; y++)
        for (let x = o; x < W; x++) {
          const i = y * W + x,
            v = (H[i - o * W - o] - H[i] - t * 1.1) * 0.5;
          if (v > sh[i]) sh[i] = v > 1 ? 1 : v;
        }
    }
    sh = G(sh, W, Hh, 0.5 * S);
    let e1, e2, e3;
    if (this.hasE) {
      e1 = this.E.map((e) => G(e, W, Hh, 1.6 * S));
      e2 = this.E.map((e) => G(e, W, Hh, 6 * S));
      e3 = this.E.map((e) => G(e, W, Hh, 8 * S));
    }
    let sb = null;
    if (shadow) {
      const o = Math.round(shadow * 0.5 * S),
        ox = Math.round(o * 0.6);
      sb = F(n);
      for (let y = o; y < Hh; y++) for (let x = ox; x < W; x++) sb[y * W + x] = this.A[(y - o) * W + x - ox];
      sb = G(sb, W, Hh, shadow * 0.4 * S);
    }
    const ow = this.w * OUT_SCALE,
      oh = this.h * OUT_SCALE,
      buf = F(ow * oh * 4),
      cl = (v, a, b) => (v < a ? a : v > b ? b : v);
    for (let y = 0, i = 0; y < Hh; y++)
      for (let x = 0; x < W; x++, i++) {
        const a = this.A[i];
        let c0 = [0, 0, 0],
          al = a;
        const em = this.hasE && this.E[0][i] + this.E[1][i] > 0;
        if (a) {
          const xm = x ? i - 1 : i,
            xp = x < W - 1 ? i + 1 : i,
            ym = y ? i - W : i,
            yp = y < Hh - 1 ? i + W : i,
            gx = ((Hs[xp] - Hs[xm]) * S) / 2,
            gy = ((Hs[yp] - Hs[ym]) * S) / 2,
            z = 1 / Math.sqrt(1 + gx * gx + gy * gy),
            nx = -gx * z,
            ny = -gy * z;
          const nl = cl(nx * L[0] + ny * L[1] + z * L[2], 0, 1),
            nh = cl(nx * V[0] + ny * V[1] + z * V[2], 0, 1),
            ao = cl(1 - 0.13 * cl(g1[i] - H[i], 0, 9) - 0.05 * cl(g2[i] - H[i], 0, 12), 0.2, 1),
            we = cl(H[i] - gw[i], 0, 1.3),
            s = sh[i],
            lt = (0.34 + 1.04 * nl * (1 - 0.72 * s)) * ao,
            sp =
              Math.pow(nh, this.gl[i]) * this.ks[i] * (1 - 0.8 * s) * ao * 0.62 +
              we * 0.17 * ao * ao * (1 - 0.6 * s) * Math.min(1, this.ks[i] * 1.3),
            wm = Math.pow(Math.max(0, ny), 1.3) * 0.45 * warm * ao;
          for (let c = 0; c < 3; c++) {
            let v = em ? this.E[c][i] : this.al[c][i] * lt + this.sp[c][i] * sp + [150, 54, 12][c] * wm;
            if (this.hasE) v += bloom * (e1[c][i] * 0.42 + e2[c][i] * 0.6) * (em ? 0.12 : 1);
            c0[c] = cl(v, 0, 255);
          }
        }
        let pr = [c0[0] * al, c0[1] * al, c0[2] * al];
        const ed = Math.min(x, y, W - 1 - x, Hh - 1 - y) / S / 7,
          fd = ed >= 1 ? 1 : ed * ed * (3 - 2 * ed);
        if (this.hasE && a < 1) {
          const m = Math.max(e3[0][i], e3[1][i], e3[2][i]);
          if (m > 0.5) {
            const ga = cl((m / 255) * 1.5 * bloom, 0, 0.85) * (1 - al) * fd;
            for (let c = 0; c < 3; c++) pr[c] += (e3[c][i] / m) * 255 * ga;
            al += ga;
          }
        }
        if (sb && al < 1) al += cl(sb[i] * 1.2, 0, 1) * sa * (1 - al) * fd;
        const o = (((y / D) | 0) * ow + ((x / D) | 0)) * 4,
          q = 1 / (D * D);
        buf[o] += pr[0] * q;
        buf[o + 1] += pr[1] * q;
        buf[o + 2] += pr[2] * q;
        buf[o + 3] += al * q;
      }
    const px = Buffer.alloc(ow * oh * 4);
    for (let i = 0; i < px.length; i += 4) {
      const a = buf[i + 3];
      if (a > 0) {
        for (let c = 0; c < 3; c++) px[i + c] = cl(Math.round(buf[i + c] / a), 0, 255);
        px[i + 3] = cl(Math.round(a * 255), 0, 255);
      }
    }
    png(name, ow, oh, px);
  }
}
const crcT = (() => {
  const t = [];
  for (let n = 0; n < 256; n++) {
    let c = n;
    for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
    t[n] = c >>> 0;
  }
  return t;
})();
const crc = (b) => {
  let c = 0xffffffff;
  for (const v of b) c = crcT[(c ^ v) & 255] ^ (c >>> 8);
  return (c ^ 0xffffffff) >>> 0;
};
function png(name, w, h, px) {
  const raw = Buffer.alloc((w * 4 + 1) * h);
  for (let y = 0; y < h; y++) {
    const o = y * (w * 4 + 1);
    raw[o] = y ? 2 : 0;
    for (let x = 0; x < w * 4; x++) raw[o + 1 + x] = (px[y * w * 4 + x] - (y ? px[(y - 1) * w * 4 + x] : 0)) & 255;
  }
  const ch = (t, d) => {
    const b = Buffer.alloc(12 + d.length);
    b.writeUInt32BE(d.length, 0);
    b.write(t, 4);
    d.copy(b, 8);
    b.writeUInt32BE(crc(b.subarray(4, 8 + d.length)), 8 + d.length);
    return b;
  };
  const hd = Buffer.alloc(13);
  hd.writeUInt32BE(w, 0);
  hd.writeUInt32BE(h, 4);
  hd[8] = 8;
  hd[9] = 6;
  fs.writeFileSync(
    path.join(OUT, name + ".png"),
    Buffer.concat([
      Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]),
      ch("IHDR", hd),
      ch("IDAT", zlib.deflateSync(raw, { level: 9 })),
      ch("IEND", Buffer.alloc(0)),
    ]),
  );
  console.log(name, w + "x" + h);
}
const ngon = (x, y, r, n, rot = 0, ry = r) =>
  Array.from({ length: n }, (_, i) => [
    x + r * Math.cos(rot + (i * 2 * Math.PI) / n),
    y + ry * Math.sin(rot + (i * 2 * Math.PI) / n),
  ]);
const cham = (x, y, w, h, c) => [
  [x + c, y],
  [x + w - c, y],
  [x + w, y + c],
  [x + w, y + h - c],
  [x + w - c, y + h],
  [x + c, y + h],
  [x, y + h - c],
  [x, y + c],
];
const mir = (p, cx) => p.map(([x, y, ...r]) => [2 * cx - x, y, ...r]);
module.exports = { C, S, P, F, G, edt, nz, NO, cells, fnoise, mul, png, ngon, cham, mir, PN, M };
