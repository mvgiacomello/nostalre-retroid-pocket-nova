// Bakes the Dwarven Forge look's pieces: `node tools/forge-theme/bake.js [piece...]`. Where each may stretch is in
// lib/renderer/src/ui_theme.rs, which cuts them.
const { C, S, ngon, cham, mir, edt } = require("./forge.js");
const T = {};
// The window's frame, with the embers in its seam lit and gone cold
const slab = (name, pw, bl, cold) => {
  // the corners are 160 long: past the shadow their irons throw on the band
  const Z = 448;
  const br = cold ? 0.68 : 1;
  const c = new C(Z, Z),
    m = 20,
    w = Z - 2 * m;
  const out = c.poly(cham(m, m, w, w, 46)),
    i1 = c.poly(cham(m + 27, m + 27, w - 54, w - 54, 34)),
    i2 = c.poly(cham(m + 32, m + 32, w - 64, w - 64, 32)),
    i3 = c.poly(cham(m + 41, m + 41, w - 82, w - 82, 28));
  c.lay(c.not(out, i3), "dark", 0, 2, 1);
  c.lay(c.not(out, i1), "iron", 2, 4.5, 5);
  // engraved chevron channel on the band, period 32 (tiles in 128)
  const ch = [];
  for (let k = 0; k < Z; k += 32) {
    for (const y of [m + 13.5]) {
      const a = [
        [k + 4, y - 5],
        [k + 9, y - 5],
        [k + 16, y + 2],
        [k + 23, y - 5],
        [k + 28, y - 5],
        [k + 16, y + 7],
      ];
      if (k >= 128 && k < Z - 128) {
        ch.push(a);
        ch.push(a.map(([x, v]) => [x, Z - v]));
        ch.push(a.map(([x, v]) => [v, x]));
        ch.push(a.map(([x, v]) => [Z - v, x]));
      }
    }
  }
  c.cut(c.poly(...ch), 2.2, 1.6, 0.6);
  c.ember(
    c.not(i1, i2),
    cold ? { dep: 3, pow: pw, hot: [58, 30, 22], mid: [40, 21, 16], low: [20, 12, 10] } : { dep: 1, pow: pw },
  );
  c.lay(c.not(i2, i3), "brass", 2, 2.6, 3, 0.82 * br * br);
  // corner gussets: angular forged brackets that break the outline
  const g = [
    [8, 64],
    [8, 22],
    [22, 8],
    [64, 8],
    [112, 8],
    [120, 16],
    [112, 48],
    [92, 48],
    [70, 62],
    [62, 70],
    [48, 92],
    [48, 112],
    [16, 120],
    [8, 112],
  ];
  const all = [
    [(x) => x, (y) => y],
    [(x) => Z - x, (y) => y],
    [(x) => x, (y) => Z - y],
    [(x) => Z - x, (y) => Z - y],
  ];
  for (const [fx, fy] of all) {
    const q = (p) => p.map(([x, y]) => [fx(x), fy(y)]);
    c.lay(c.poly(q(g)), "iron", 6, 4, 5, 1.15);
    c.lay(
      c.poly(
        q([
          [16, 60],
          [16, 26],
          [26, 16],
          [60, 16],
          [100, 16],
          [102, 24],
          [64, 30],
          [30, 64],
          [24, 102],
          [16, 100],
        ]),
      ),
      "brass",
      10,
      3,
      3,
      br,
    );
    c.bolt(fx(47), fy(47), 12, "steel");
    c.rivet(fx(100), fy(38), 4);
    c.rivet(fx(38), fy(100), 4);
    c.rivet(fx(30), fy(30), 4.5, "copper");
  }
  c.render(name, { shadow: 14, bloom: bl });
};
T.slab = () => slab("slab", 0.95, 0.9);
T.slab_cold = () => slab("slab_cold", 0.8, 0.1, 1);
// The ground under everything
T.plate = () => {
  const c = new C(256, 256);
  // the joint between two sheets, at the left and the top only: the picture repeats
  c.put(
    c.fn(() => true),
    "plate",
    () => 0,
    0.45,
  );
  c.lay(
    c.fn((x, y) => x > 1.2 && y > 1.2),
    "plate",
    0,
    2,
    1.4,
  );
  c.render("plate");
};
// The recess an item's picture stands in
T.well = () => {
  const Z = 256,
    m = 8,
    w = 240,
    c = new C(Z, Z),
    o = c.poly(cham(m, m, w, w, 18)),
    i = c.poly(cham(m + 7, m + 7, w - 14, w - 14, 14)),
    b = c.poly(cham(m + 4, m + 4, w - 8, w - 8, 16));
  c.lay(c.not(o, i), "iron", 2, 3, 4.5, 1.15);
  c.lay(c.not(b, i), "copper", 1.5, 1.5, 1.5, 0.8);
  c.put(i, "plate", () => -4, 0.9);
  for (const [x, y, sx, sy] of [
    [m, m, 1, 1],
    [m + w, m, -1, 1],
    [m, m + w, 1, -1],
    [m + w, m + w, -1, -1],
  ])
    c.lay(
      c.poly(
        [
          [-3, 15],
          [-3, 3],
          [3, -3],
          [15, -3],
          [29, -3],
          [25, 7],
          [13, 9],
          [9, 13],
          [7, 25],
          [-3, 29],
        ].map(([a, b]) => [x + a * sx, y + b * sy]),
      ),
      "iron",
      6,
      2.6,
      3.6,
      1.35,
    );
  c.render("well", { shadow: 6, bloom: 0.9 });
};
// A list's line, and the one the keys are on
const row = (n, sel) => {
  const c = new C(192, 64),
    o = c.poly(cham(8, 8, 176, 48, 10)),
    i = c.poly(cham(11, 11, 170, 42, 8));
  c.lay(o, sel ? "brass" : "iron", 1, 2, 3, sel ? 1 : 0.9);
  if (sel) {
    const e = c.poly(cham(13, 13, 166, 38, 7));
    c.ember(c.not(i, e), { dep: 3, pow: 0.9 });
    c.lay(e, "hot", -1, 3, 2.5, 0.62);
  } else c.lay(i, "plate", 1.2, 2, 1.6, 1.35);
  c.render(n, { shadow: 7, bloom: 0.8 });
};
T.row = () => row("row", 0);
T.row_pick = () => row("row_pick", 1);
// The wedge that marks it
T.pick = () => {
  const c = new C(40, 48),
    at = (points) => c.poly(points.map(([x, y]) => [x * 0.6, y * 0.6 - 4.8]));
  c.lay(
    at([
      [8, 18],
      [34, 18],
      [56, 48],
      [34, 78],
      [8, 78],
      [18, 48],
    ]),
    "brass",
    2,
    3,
    4.2,
  );
  c.ember(
    at([
      [25, 34],
      [31, 34],
      [42, 48],
      [31, 62],
      [25, 62],
      [32, 48],
    ]),
    { dep: 2 },
  );
  c.render("pick", { shadow: 4 });
};
// A button, and the one that does something
const btn = (n, mat, hot) => {
  const c = new C(208, 82),
    k = 17,
    o = c.poly(cham(8, 8, 192, 66, k)),
    a = c.poly(cham(13, 13, 182, 56, k - 2)),
    i = c.poly(cham(16, 16, 176, 50, k - 3));
  c.lay(o, "iron", 0, 4, 5, 1.2);
  if (hot) c.ember(c.not(a, i), { dep: 3, pow: 0.62 });
  else c.lay(c.not(a, i), "copper", 4, 1.4, 1.6, 0.85);
  c.lay(i, mat, hot ? 2 : 3, 4, 4, hot ? 0.8 : 1.5);
  c.render(n, { shadow: 9, bloom: hot ? 0.3 : 0.8 });
};
T.btn = () => btn("btn", "plate", 0);
T.btn_hot = () => btn("btn_hot", "hot", 1);
// A controller's button on it
T.cap = () => {
  const c = new C(96, 44);
  c.lay(c.poly(cham(4, 4, 88, 36, 11)), "brass", 0, 3, 4);
  c.lay(c.poly(cham(8, 8, 80, 28, 9)), "dark", 2, 2.4, 3, 0.9);
  c.render("cap", { shadow: 4 });
};
// A seam between two parts of a window
T.divider = () => {
  const c = new C(192, 28);
  c.ember(
    c.poly([
      [4, 14],
      [70, 12.6],
      [122, 12.6],
      [188, 14],
      [122, 15.4],
      [70, 15.4],
    ]),
    { dep: 0, pow: 1 },
  );
  c.lay(
    c.poly([
      [78, 14],
      [88, 6],
      [104, 6],
      [114, 14],
      [104, 22],
      [88, 22],
    ]),
    "brass",
    2,
    3,
    4,
  );
  c.lay(
    c.poly([
      [88, 14],
      [96, 9.5],
      [104, 14],
      [96, 18.5],
    ]),
    "iron",
    5,
    2,
    2.4,
    1.2,
  );
  c.render("divider", { bloom: 0.7 });
};
// A card's socket, empty and filled
const sock = (n, f) => {
  const c = new C(40, 40);
  c.lay(c.poly(ngon(20, 20, 16, 6, Math.PI / 6)), "brass", 0, 3, 4);
  const i = c.poly(ngon(20, 20, 11, 6, Math.PI / 6));
  c.lay(i, "dark", 4, 1.5, -4, 0.6);
  if (f) {
    const m = c.poly(ngon(20, 20, 10, 6, Math.PI / 6));
    c.ember(m, { dep: 0, pow: 1.1, hot: [214, 255, 170], mid: [92, 190, 84], low: [24, 92, 36] });
  }
  c.render(n, { shadow: 4, bloom: f ? 0.5 : 1 });
};
T.socket = () => sock("socket", 0);
T.socket_full = () => sock("socket_full", 1);
// The Forge-Father's mask, the crest over a window
const mask = (name, k) => {
  const W = Math.round(150 * k),
    H = Math.round(160 * k),
    cx = W / 2,
    oy = 8 * k,
    c = new C(W, H);
  const facet = (ps, mat, tint = 1) => {
    for (const side of [1, -1]) {
      const p = ps.map(([x, y, z]) => [cx + side * x * k, oy + y * k, z * k]);
      const m = c.poly(p);
      // least-squares plane through the vertices
      let n = p.length,
        sx = 0,
        sy = 0,
        sz = 0;
      for (const [x, y, z] of p) {
        sx += x;
        sy += y;
        sz += z;
      }
      sx /= n;
      sy /= n;
      sz /= n;
      let a = 0,
        b = 0,
        d = 0,
        e = 0,
        f = 0;
      for (const [x, y, z] of p) {
        const u = x - sx,
          v = y - sy,
          w = z - sz;
        a += u * u;
        b += u * v;
        d += v * v;
        e += u * w;
        f += v * w;
      }
      const det = a * d - b * b || 1,
        gx = (e * d - f * b) / det,
        gy = (a * f - b * e) / det;
      const E = edt(m, c.W, c.Hh);
      c.put(m, mat, (i, x, y) => sz + gx * (x - sx) + gy * (y - sy) - 1.6 * (1 - Math.min(1, E[i] / S / 1.4)), tint);
    }
  };
  // beard, back to front
  facet(
    [
      [30, 86, 6],
      [48, 74, 2],
      [52, 96, 0],
      [44, 122, 0],
      [34, 128, 2],
      [28, 108, 7],
    ],
    "copper",
    0.8,
  );
  facet(
    [
      [14, 98, 12],
      [30, 92, 9],
      [36, 112, 6],
      [30, 136, 3],
      [22, 142, 3],
      [14, 124, 9],
    ],
    "copper",
    0.95,
  );
  facet(
    [
      [0, 94, 20],
      [15, 96, 14],
      [17, 122, 10],
      [9, 142, 8],
      [0, 148, 14],
    ],
    "copper",
    1.08,
  );
  // beard rings
  facet(
    [
      [0, 124, 22],
      [17, 120, 15],
      [16, 130, 14],
      [0, 134, 21],
    ],
    "brass",
  );
  facet(
    [
      [20, 124, 12],
      [35, 118, 9],
      [33, 127, 8],
      [21, 133, 11],
    ],
    "brass",
    0.9,
  );
  // ear flanges
  facet(
    [
      [44, 42, 10],
      [58, 30, 4],
      [70, 34, 1],
      [64, 62, 1],
      [52, 80, 3],
      [46, 70, 8],
    ],
    "iron",
    1.15,
  );
  facet(
    [
      [52, 44, 12],
      [63, 40, 7],
      [59, 60, 6],
      [52, 68, 9],
    ],
    "brass",
    0.85,
  );
  // helm dome
  facet(
    [
      [0, 0, 20],
      [14, 2, 20],
      [12, 46, 36],
      [0, 48, 38],
    ],
    "iron",
    1.2,
  );
  facet(
    [
      [12, 3, 21],
      [32, 9, 14],
      [30, 42, 30],
      [12, 46, 36],
    ],
    "iron",
    1.1,
  );
  facet(
    [
      [32, 9, 14],
      [46, 24, 5],
      [48, 44, 12],
      [30, 42, 30],
    ],
    "iron",
    1.0,
  );
  // crest ridge
  facet(
    [
      [0, -4, 30],
      [7, 0, 28],
      [7, 44, 42],
      [0, 50, 46],
    ],
    "brass",
    1.05,
  );
  // cheeks
  facet(
    [
      [12, 66, 28],
      [36, 62, 22],
      [48, 54, 12],
      [50, 78, 8],
      [36, 92, 14],
      [14, 86, 24],
    ],
    "iron",
    1.25,
  );
  // brow, angled down to the nose
  facet(
    [
      [0, 52, 46],
      [8, 48, 44],
      [34, 38, 34],
      [50, 38, 16],
      [50, 50, 15],
      [34, 53, 32],
      [12, 64, 40],
      [0, 66, 44],
    ],
    "brass",
    1.1,
  );
  // nose
  facet(
    [
      [0, 58, 54],
      [7, 62, 46],
      [12, 84, 38],
      [8, 90, 38],
      [0, 92, 44],
    ],
    "iron",
    1.6,
  );
  // moustache
  facet(
    [
      [0, 88, 36],
      [12, 86, 32],
      [34, 92, 22],
      [46, 84, 12],
      [50, 96, 8],
      [36, 110, 14],
      [16, 104, 24],
      [0, 98, 30],
    ],
    "copper",
    1.25,
  );
  for (const s of [-1, 1]) {
    const e = [
      [14, 68],
      [36, 58],
      [38, 64],
      [30, 71],
      [16, 74],
    ].map(([x, y]) => [cx + s * x * k, oy + y * k]);
    c.ember(c.poly(e), { dep: 8, pow: 1.25, hot: [255, 238, 170] });
  }
  for (const s of [-1, 1]) {
    c.rivet(cx + s * 39 * k, oy + 45 * k, 2.6 * k);
    c.rivet(cx + s * 22 * k, oy + 51 * k, 2.6 * k);
    c.rivet(cx + s * 42 * k, oy + 74 * k, 2.8 * k, "brass");
  }
  c.render(name, { shadow: 8, bloom: 0.9 });
};
T.crest = () => mask("crest", 0.74);
const only = process.argv.slice(2);
for (const k of only.length ? only : Object.keys(T)) T[k]();
