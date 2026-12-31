// Bakes the Dwarven Forge look's pieces: `node tools/forge-theme/bake.js [piece...]`. Where each may stretch is in
// lib/renderer/src/ui_theme.rs, which cuts them.
const { C, S, P, PN, cells, fnoise, png, ngon, cham, mir, edt } = require("./forge.js");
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
// The slimmer frame of a dialog, with embers in its seam and without
const panel = (n, hot) => {
  const Z = 272,
    c = new C(Z, Z),
    m = 14,
    w = Z - 2 * m;
  const at = (d, k) => c.poly(cham(m + d, m + d, w - 2 * d, w - 2 * d, k));
  const o = at(0, 22),
    a = at(11, 16),
    b = at(14, 15),
    i = at(18, 13);
  c.lay(c.not(o, i), "dark", 0, 2, 1);
  c.lay(c.not(o, a), "iron", 1.5, 3.4, 4, 1.1);
  if (hot) c.ember(c.not(a, b), { dep: 1, pow: 0.9 });
  c.lay(c.not(b, i), hot ? "brass" : "copper", 1.5, 1.8, 2, hot ? 0.85 : 0.6);
  const g = [
    [-5, 30],
    [-5, 7],
    [7, -5],
    [30, -5],
    [40, -5],
    [44, 0],
    [39, 12],
    [27, 13],
    [13, 27],
    [12, 39],
    [0, 44],
    [-5, 40],
  ];
  for (const [x, y, p, q] of [
    [m, m, 1, 1],
    [m + w, m, -1, 1],
    [m, m + w, 1, -1],
    [m + w, m + w, -1, -1],
  ]) {
    c.lay(c.poly(g.map(([u, v]) => [x + u * p, y + v * q])), "iron", 5, 2.8, 4, 1.25);
    c.bolt(x + 9 * p, y + 9 * q, 4.6, "steel");
    c.rivet(x + 31 * p, y + 4 * q, 2.4);
    c.rivet(x + 4 * p, y + 31 * q, 2.4);
  }
  c.render(n, { shadow: 9 });
};
T.panel = () => panel("panel", 0);
T.panel_hot = () => panel("panel_hot", 1);
// The frame of a small plate on the world: names, the party, a quest
T.panel_s = () => {
  const Z = 224,
    c = new C(Z, Z),
    m = 10,
    w = Z - 2 * m;
  const at = (d, k) => c.poly(cham(m + d, m + d, w - 2 * d, w - 2 * d, k));
  const o = at(0, 12),
    a = at(6, 9),
    i = at(8.5, 8);
  c.lay(c.not(o, i), "dark", 0, 2, 1);
  c.lay(c.not(o, a), "iron", 1.5, 2.4, 3, 1.1);
  c.lay(c.not(a, i), "copper", 1.5, 1.4, 1.6, 0.68);
  const g = [
    [-3, 14],
    [-3, 4],
    [4, -3],
    [14, -3],
    [20, -3],
    [22, 0],
    [18, 6],
    [13, 7],
    [7, 13],
    [6, 18],
    [0, 22],
    [-3, 20],
  ];
  for (const [x, y, p, q] of [
    [m, m, 1, 1],
    [m + w, m, -1, 1],
    [m, m + w, 1, -1],
    [m + w, m + w, -1, -1],
  ]) {
    c.lay(c.poly(g.map(([u, v]) => [x + u * p, y + v * q])), "iron", 5, 2.2, 3, 1.3);
    c.bolt(x + 5 * p, y + 5 * q, 3.2, "steel");
  }
  c.render("panel_s", { shadow: 7 });
};
// The round map's collar
T.collar = () => {
  const Z = 300,
    q = Z / 2,
    c = new C(Z, Z);
  const hole = c.circ(q, q, 126),
    rim = c.circ(q, q, 144);
  c.lay(c.not(rim, hole), "iron", 0, 4, 5, 1.05);
  c.ember(c.ring(q, q, 134.5, 132), { dep: 2 });
  c.lay(c.ring(q, q, 132, 126), "brass", 4, 2, 2.6);
  for (let k = 0; k < 8; k++) {
    const a = (k * Math.PI) / 4 + Math.PI / 8;
    const t = (r, d) => [q + r * Math.cos(a) - d * Math.sin(a), q + r * Math.sin(a) + d * Math.cos(a)];
    c.lay(c.not(c.poly([t(130, -15), t(146, -12), t(146, 12), t(130, 15)]), hole), "iron", 5, 2.8, 4, 1.3);
    c.bolt(...t(139, 0), 4.4, "steel", k);
  }
  c.render("collar", { shadow: 5 });
};
// The ground of a full-screen page: courses of big riveted sheets
T.wall = () => {
  const c = new C(384, 384);
  c.put(
    c.fn(() => 1),
    "plate",
    () => 0,
    0.5,
  );
  for (let r = -1; r < 3; r++)
    for (let k = -1; k < 3; k++)
      c.lay(c.poly(cham(k * 256 + (r & 1 ? 128 : 0) + 2, r * 128 + 2, 252, 124, 8)), "plate", 1, 3, 3, 1.0);
  for (let r = -1; r < 3; r++)
    for (let k = -1; k < 3; k++)
      for (const [x, z] of [
        [14, 14],
        [14, 110],
        [242, 14],
        [242, 110],
      ]) {
        const X = k * 256 + (r & 1 ? 128 : 0) + x,
          Y = r * 128 + z;
        if (X > 8 && Y > 8 && X < 376 && Y < 376) c.rivet(X, Y, 4, "dark");
      }
  c.render("wall");
};
// A skill's or an item's slot, and the one the keys are on
const slot = (n, pick) => {
  const w = 160,
    m = 8,
    c = new C(w + 16, w + 16);
  const at = (d, k) => c.poly(cham(m + d, m + d, w - 2 * d, w - 2 * d, k));
  const o = at(0, 8),
    b = at(2.6, 7),
    i = at(4.4, 6);
  c.lay(c.not(o, i), pick ? "brass" : "iron", 2, 2.2, 3, pick ? 1.1 : 1.15);
  if (pick) c.ember(c.not(b, i), { dep: 3 });
  else c.lay(c.not(b, i), "copper", 1.5, 1, 1, 0.8);
  c.put(i, "plate", () => -3, 0.85);
  const g = [
    [-2, 8],
    [-2, 3],
    [3, -2],
    [8, -2],
    [15, -2],
    [13, 4],
    [7, 5],
    [5, 7],
    [4, 13],
    [-2, 15],
  ];
  for (const [x, y, p, q] of [
    [m, m, 1, 1],
    [m + w, m, -1, 1],
    [m, m + w, 1, -1],
    [m + w, m + w, -1, -1],
  ])
    c.lay(c.poly(g.map(([u, v]) => [x + u * p, y + v * q])), pick ? "brass" : "iron", 5, 1.8, 2.4, pick ? 1.15 : 1.35);
  c.render(n, { shadow: 5, bloom: 0.9 });
};
T.slot = () => slot("slot", 0);
T.slot_pick = () => slot("slot_pick", 1);
// A small brass-rimmed plate for a word or two
T.tag = () => {
  const c = new C(160, 40);
  c.lay(c.poly(cham(4, 4, 152, 32, 9)), "brass", 1, 2.4, 3);
  c.lay(c.poly(cham(7, 7, 146, 26, 7)), "plate", 2, 1.4, -1.4, 0.8);
  c.render("tag", { shadow: 4 });
};
// The rim of a bar, and what fills one
T.trough = () => {
  const c = new C(160, 36),
    o = c.poly(cham(4, 4, 152, 28, 6)),
    i = c.poly(cham(8, 8, 144, 20, 3));
  c.lay(c.not(o, i), "iron", 2, 1.8, 2.6, 1.3);
  c.lay(c.not(c.poly(cham(6.4, 6.4, 147.2, 23.2, 4.4)), i), "brass", 2, 0.9, 0.9, 0.75);
  c.put(i, "plate", () => -3, 0.55);
  c.render("trough", { shadow: 4 });
};
const fluid = (n, ramp, kind, seed) => {
  const W = PN,
    a = cells(19, seed, 1),
    b = fnoise(6, seed + 1),
    e = fnoise(1.8, seed + 2);
  const u = fnoise(7, seed + 3),
    v = fnoise(7, seed + 4),
    f = fnoise(9, seed + 5),
    px = Buffer.alloc(P * P * 4);
  const R = (t) => {
    t = Math.max(0, Math.min(0.999, t)) * (ramp.length - 1);
    const i = t | 0,
      f = t - i;
    return ramp[i].map((v, k) => v + (ramp[i + 1][k] - v) * f);
  };
  const w = (a, x, y) => a[((((y | 0) % W) + W) % W) * W + ((((x | 0) % W) + W) % W)];
  for (let y = 0; y < P; y++)
    for (let x = 0; x < P; x++) {
      const s = [0, 0, 0];
      for (let j = 0; j < S; j++)
        for (let i = 0; i < S; i++) {
          const X = x * S + i,
            Y = y * S + j,
            q = Y * W + X,
            dx = u[q] * 15,
            dy = v[q] * 15;
          let t;
          if (kind === "lava") {
            const g = Math.exp(-w(a, X + dx, Y + dy) * 5.5),
              m = 1 / (1 + Math.exp(-2.2 * (f[q] + 0.1)));
            t = 0.34 + 0.5 * g * (0.25 + 0.9 * m) + 0.13 * m + 0.055 * b[q] + 0.02 * e[q];
          } else {
            const r = Math.exp(-Math.abs(w(b, X + dx * 1.6, Y + dy * 1.6)) * 5);
            const r2 = Math.exp(-Math.abs(w(u, X - dy, Y + dx)) * 8);
            t = 0.34 + 0.36 * r + 0.2 * r2 + 0.07 * f[q];
          }
          const c = R(t);
          for (let k = 0; k < 3; k++) s[k] += c[k] / (S * S);
        }
      const o = (y * P + x) * 4;
      for (let k = 0; k < 3; k++) px[o + k] = Math.min(255, s[k]);
      px[o + 3] = 255;
    }
  png(n, P, P, px);
};
T.fluid_hp = () =>
  fluid(
    "fluid_hp",
    [
      [38, 0, 8],
      [92, 2, 18],
      [146, 8, 30],
      [196, 22, 48],
      [240, 104, 122],
    ],
    "lava",
    21,
  );
T.fluid_sp = () =>
  fluid(
    "fluid_sp",
    [
      [4, 20, 66],
      [10, 52, 140],
      [22, 100, 206],
      [70, 176, 250],
      [214, 246, 255],
    ],
    "plasma",
    31,
  );
T.fluid_xp = () =>
  fluid(
    "fluid_xp",
    [
      [110, 44, 4],
      [184, 92, 10],
      [232, 146, 24],
      [255, 200, 80],
      [255, 244, 190],
    ],
    "lava",
    41,
  );
const only = process.argv.slice(2);
for (const k of only.length ? only : Object.keys(T)) T[k]();
