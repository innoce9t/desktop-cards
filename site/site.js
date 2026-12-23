// Desktop Cards page: the hero animation, the copy button and the little desktop you can try. The page reads fine without it.
document.documentElement.classList.add('js');
for (const b of document.querySelectorAll('[data-copy]')) {
  b.hidden = false;
  b.addEventListener('click', async () => {
    try { await navigator.clipboard.writeText(document.getElementById(b.dataset.copy).textContent.trim()); b.textContent = 'Copied'; }
    catch { b.textContent = 'Select and copy'; }
    setTimeout(() => { b.textContent = 'Copy'; }, 2000);
  });
}

const desk = document.querySelector('.desk');
const hint = document.querySelector('.hint');
const SMALL = desk.clientWidth < 700; // a phone gets fewer, smaller icons
const CELL = SMALL ? 68 : 90, ICON = CELL - 2, HEAD = 40;
const COLORS = { pptx: '#f08a5d', docx: '#5b8def', xlsx: '#3fae7a', pdf: '#e25b5b', png: '#9a7bea', zip: '#e7b93f', txt: '#9aa0ad', mp3: '#e072b0' };
const FILES = ['Slides.pptx', 'Budget.xlsx', 'Photo 1.png', 'Invoice.pdf', 'Notes.txt', 'Plan.docx', 'Backup.zip', 'Photo 2.png', 'Ticket.pdf', 'Song.mp3', 'Draft.docx', 'Costs.xlsx', 'Logo.png', 'Agenda.pdf', 'Ideas.txt'].slice(0, SMALL ? 10 : 15);
const NAMES = ['Work', 'Photos', 'Papers', 'Later', 'Downloads'];
let seed = 11;
const rnd = () => (seed = (seed * 16807) % 2147483647) / 2147483647;
const ext = (n) => n.split('.').pop();
const icons = FILES.map((name) => {
  const el = document.createElement('div');
  el.className = 'ico';
  el.style.width = `${ICON}px`;
  el.innerHTML = `<svg viewBox="0 0 62 68" aria-hidden="true"><path d="M8 0h32l16 16v46a6 6 0 0 1-6 6H8a6 6 0 0 1-6-6V6a6 6 0 0 1 6-6z" fill="#fff"/><path d="M40 0l16 16H44a4 4 0 0 1-4-4z" fill="#cfd2dd"/><rect x="2" y="36" width="54" height="22" fill="${COLORS[ext(name)]}"/></svg>`;
  el.append(name);
  desk.append(el);
  return { name, el, x: 0, y: 0, fence: null };
});
let fences = [];
const at = (i, x, y) => { i.x = x; i.y = y; i.el.style.transform = `translate(${x}px,${y}px)`; };
const clamp = (v, a, b) => Math.max(a, Math.min(b, v));

function scatter() {
  fences.forEach((f) => f.el.remove());
  fences = [];
  desk.classList.remove('hide', 'priv');
  press('hide', false); press('priv', false);
  const cols = Math.max(3, Math.floor(desk.clientWidth / 130)), rows = Math.ceil(FILES.length / cols) + 1;
  const spots = Array.from({ length: cols * rows }, (_, i) => [rnd(), i]).sort((a, b) => a[0] - b[0]).map((s) => s[1]);
  icons.forEach((i, n) => {
    i.fence = null; i.el.classList.remove('in', 'rolled');
    const s = spots[n], h = (desk.clientHeight - 150) / rows;
    at(i, clamp((s % cols + .2 + rnd() * .4) * (desk.clientWidth / cols), 4, desk.clientWidth - CELL), 8 + Math.floor(s / cols) * h + rnd() * 24);
  });
  say('Drag on the desktop to draw a card');
}
const say = (t) => { hint.textContent = t; };
const cols = (f) => Math.max(1, Math.floor((f.w - 8) / CELL));
function layout(f) {
  const own = icons.filter((i) => i.fence === f), c = cols(f);
  f.h = f.rolled ? HEAD : Math.max(f.base, HEAD + Math.ceil(own.length / c) * CELL + 6);
  Object.assign(f.el.style, { left: `${f.x}px`, top: `${f.y}px`, width: `${f.w}px`, height: `${f.h}px` });
  own.forEach((i, n) => {
    i.el.classList.add('in'); i.el.classList.toggle('rolled', f.rolled);
    at(i, f.x + 5 + (n % c) * ((f.w - 8) / c) + ((f.w - 8) / c - ICON) / 2, f.y + (f.rolled ? 0 : HEAD + Math.floor(n / c) * CELL));
  });
}
function fence(name, x, y, w, h) {
  const el = document.createElement('div');
  el.className = 'fen';
  const title = document.createElement('b');
  title.textContent = name;
  el.append(title);
  desk.insertBefore(el, desk.firstChild);
  const f = { name, el, x, y, w, base: h, h, rolled: false };
  el.addEventListener('pointerenter', () => peek(f, true));
  el.addEventListener('pointerleave', () => peek(f, false));
  fences.push(f);
  return f;
}
const peek = (f, on) => { f.el.classList.toggle('peek', on); icons.forEach((i) => i.fence === f && i.el.classList.toggle('peek', on)); };
const press = (id, on) => document.querySelector(`[data-do="${id}"]`).setAttribute('aria-pressed', on);

function tidy() {
  scatter();
  const W = desk.clientWidth, two = W < 700;
  const w = two ? W / 2 - 18 : Math.min(300, W / 3 - 24);
  const sets = [['Work', (n) => /pptx|docx|xlsx/.test(n)], ['Photos', (n) => /png/.test(n)], ['Papers', (n) => /pdf|txt/.test(n)], ['Downloads', () => true]];
  let left = [...icons];
  const right = W - w - 12;
  sets.forEach(([name, want], k) => {
    const own = left.filter((i) => want(i.name));
    left = left.filter((i) => !own.includes(i));
    const x = k % 2 ? right : 12, above = fences[k - 2], f = fence(name, x, above ? above.y + above.h + 12 : 12, w, HEAD + CELL);
    own.forEach((i) => { i.fence = f; });
    layout(f);
  });
  say('Double-click a title to roll it up, or drag one to move it');
}

let drag = null;
const spot = (e) => { const r = desk.getBoundingClientRect(); return [e.clientX - r.left, e.clientY - r.top]; };
desk.addEventListener('pointerdown', (e) => {
  if (e.button > 0) return;
  const [x, y] = spot(e), f = fences.find((q) => q.el.contains(e.target));
  desk.setPointerCapture(e.pointerId);
  if (f) { drag = { f, dx: x - f.x, dy: y - f.y }; return; }
  if (desk.classList.contains('hide')) return;
  const rub = document.createElement('div');
  rub.className = 'rub';
  desk.append(rub);
  drag = { rub, x, y };
});
desk.addEventListener('pointermove', (e) => {
  if (!drag) return;
  const [x, y] = spot(e);
  if (drag.f) {
    const { f } = drag;
    f.x = clamp(x - drag.dx, 0, desk.clientWidth - f.w); f.y = clamp(y - drag.dy, 0, desk.clientHeight - HEAD);
    layout(f);
  } else {
    drag.box = [Math.min(x, drag.x), Math.min(y, drag.y), Math.abs(x - drag.x), Math.abs(y - drag.y)];
    const [a, b, c, d] = drag.box;
    Object.assign(drag.rub.style, { left: `${a}px`, top: `${b}px`, width: `${c}px`, height: `${d}px` });
  }
});
function drop() {
  if (!drag) return;
  const { rub, box } = drag;
  drag = null;
  if (!rub) return;
  rub.remove();
  if (!box || box[2] < 60 || box[3] < 40) return;
  const [x, y, w, h] = box;
  const f = fence(NAMES[fences.length % NAMES.length], x, y, Math.max(w, 110), Math.max(h, HEAD + CELL));
  f.x = clamp(x, 0, Math.max(0, desk.clientWidth - f.w));
  icons.forEach((i) => { if (!i.fence && i.x + 44 > x && i.x + 44 < x + w && i.y + 40 > y && i.y + 40 < y + h) i.fence = f; });
  const n = icons.filter((i) => i.fence === f).length;
  layout(f);
  say(n ? `“${f.name}” holds ${n} ${n === 1 ? 'file' : 'files'} now. Drag it by its title` : 'An empty card. Draw one around some files');
}
desk.addEventListener('pointerup', drop);
desk.addEventListener('pointercancel', () => { drag?.rub?.remove(); drag = null; }); // the page is scrolling
let last = 0, lastF = null;
desk.addEventListener('click', (e) => { // the pointer is captured, so find what was under it
  const [x, y] = spot(e), f = fences.find((q) => x >= q.x && x <= q.x + q.w && y >= q.y && y <= q.y + HEAD) || null;
  const twice = e.timeStamp - last < 400 && f === lastF;
  last = twice ? 0 : e.timeStamp; lastF = f;
  if (!twice) return;
  if (f && !desk.classList.contains('hide')) { f.rolled = !f.rolled; layout(f); } else if (!f) act('hide');
});
function act(id) {
  if (id === 'tidy') return tidy();
  if (id === 'reset') return scatter();
  if (!fences.length) tidy();
  const on = desk.classList.toggle(id);
  press(id, on);
  say(id === 'hide' ? (on ? 'Hidden. Press Hide again to bring them back' : 'Back where they were') : on ? 'Names and icons are covered. Point at a card to see it' : 'Everything is readable again');
}
for (const b of document.querySelectorAll('[data-do]')) b.addEventListener('click', () => act(b.dataset.do));
scatter();
let width = desk.clientWidth;
addEventListener('resize', () => { if (desk.clientWidth !== width) { width = desk.clientWidth; scatter(); } });

// ---- Hero: on a dotted grid, fences are drawn the way you right-drag one, their cells light up,
// and the scattered files glide into them. They hold, let go, and form again somewhere else.
{
  const main = document.querySelector('main'), stage = document.querySelector('.stage'), cv = document.querySelector('.grid-fx'), ctx = cv.getContext('2d');
  const still = matchMedia('(prefers-reduced-motion: reduce)').matches;
  const G = 18, CELL = 36, HEAD = 28, T = 10.5; // grid step, fence cell, title bar, one cycle in seconds
  const ACC = '255,180,135';
  const COL = ['#f08a5d', '#5b8def', '#3fae7a', '#e25b5b', '#9a7bea', '#e7b93f', '#9aa0ad', '#e072b0'];
  const NAMES = ['Work', 'Photos', 'Papers', 'Downloads', 'Projects', 'Invoices', 'Music', 'Screenshots'];
  let W = 0, H = 0, wide = true, files = [], plan = null, cyc = -1, seed = 3, visible = true, running = false, dots = null;
  const rnd = () => (seed = (seed * 16807) % 2147483647) / 2147483647;
  const clamp = (v) => Math.max(0, Math.min(1, v)), ease = (t) => (t < .5 ? 4 * t * t * t : 1 - (-2 * t + 2) ** 3 / 2);
  const snap = (v) => Math.round(v / G) * G;
  let S = { x: 0, y: 0, w: 0, h: 0 };
  const base = (x, y) => .1 * Math.max(0, 1 - Math.hypot((x - W / 2) / (W * .62), (y - S.y - S.h / 2) / (H * .9)));
  function size() { // the canvas covers the top of the page; the fences form inside the stage above the headline
    const r = main.getBoundingClientRect(), k = stage.getBoundingClientRect();
    W = main.clientWidth; S = { x: k.left - r.left, y: k.top - r.top, w: k.width, h: k.height }; H = Math.ceil(S.y + S.h + 60); cv.style.height = `${H}px`;
    const dpr = Math.min(2, devicePixelRatio || 1); cv.width = W * dpr; cv.height = H * dpr; ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    wide = S.w >= 700; seed = 3;
    dots = new OffscreenCanvas(cv.width, cv.height); const d = dots.getContext('2d'); d.setTransform(dpr, 0, 0, dpr, 0, 0);
    for (let y = G / 2; y < H; y += G) for (let x = G / 2; x < W; x += G) { d.fillStyle = `rgba(255,255,255,${base(x, y)})`; d.fillRect(x - .7, y - .7, 1.4, 1.4); }
    cyc = -1;
  }
  function layout(k) { // a row of fences across the stage, snapped to the grid
    seed = 7 + k * 31; const fences = [], nf = wide ? 4 : 2, slot = S.w / nf;
    for (let z = 0; z < nf; z++) {
      const cols = Math.max(2, Math.min(Math.floor((slot - 30) / CELL), 2 + Math.floor(rnd() * 3))), rows = 1 + Math.floor(rnd() * 3);
      const w = cols * CELL + 14, h = HEAD + rows * CELL + 8;
      const x = snap(S.x + z * slot + (slot - w) * (.2 + rnd() * .6)), y = snap(S.y + (S.h - h) * (.15 + rnd() * .7));
      fences.push({ x, y, w, h, cols, rows, name: NAMES[(k * 3 + z) % NAMES.length], s: .3 + [0, 2, 1, 3][z % 4] * .5, files: [] });
    }
    // exactly one scattered file per cell, so every file finds a home and no cell stays empty
    const n = fences.reduce((a, q) => a + q.cols * q.rows, 0), spread = Math.min(W - 30, S.w + (wide ? 160 : 0));
    files = Array.from({ length: n }, (_, i) => ({ x: W / 2 - spread / 2 + 12 + rnd() * (spread - 24), y: S.y + 16 + rnd() * (S.h - 32), c: COL[Math.floor(rnd() * COL.length)], ph: rnd() * 7 }));
    for (const i of files.map((f, i) => i).sort(() => rnd() - .5)) {
      const f = files[i]; let best = null, bd = 1e9;
      for (const q of fences) if (q.files.length < q.cols * q.rows) { const d = Math.hypot(q.x + q.w / 2 - f.x, q.y + q.h / 2 - f.y); if (d < bd) { bd = d; best = q; } }
      best.files.push(i);
    }
    for (const q of fences) q.files.sort((a, b) => files[a].x - files[b].x); // fill cells from the side the files come from
    return fences;
  }
  function glyph(x, y, c, a, s = 1) { // a little file, like the ones on the desktop
    ctx.globalAlpha = a; ctx.fillStyle = '#fff'; ctx.beginPath(); ctx.roundRect(x - 7 * s, y - 9 * s, 14 * s, 18 * s, 2 * s); ctx.fill();
    ctx.fillStyle = c; ctx.fillRect(x - 7 * s, y + 1 * s, 14 * s, 5 * s); ctx.fillStyle = '#cfd2dd'; ctx.beginPath(); ctx.moveTo(x + 2 * s, y - 9 * s); ctx.lineTo(x + 7 * s, y - 4 * s); ctx.lineTo(x + 2 * s, y - 4 * s); ctx.fill(); ctx.globalAlpha = 1;
  }
  const spark = (x, y, r = 22, a = 1) => { const g = ctx.createRadialGradient(x, y, 0, x, y, r); g.addColorStop(0, `rgba(255,250,240,${a})`); g.addColorStop(.2, `rgba(${ACC},${.8 * a})`); g.addColorStop(1, `rgba(${ACC},0)`); ctx.fillStyle = g; ctx.beginPath(); ctx.arc(x, y, r, 0, 7); ctx.fill(); };
  function frame(ms) {
    const t = still ? 6 : ms / 1000, k = Math.floor(t / T), c = still ? 6 : t % T;
    if (k !== cyc) { cyc = k; plan = layout(k); }
    ctx.clearRect(0, 0, W, H);
    const out = clamp((c - 8.8) / 1.2), live = (q) => clamp((c - q.s) / .75);
    // the dotted grid, and brighter dots near the edges of each fence being drawn
    ctx.save(); ctx.setTransform(1, 0, 0, 1, 0, 0); ctx.drawImage(dots, 0, 0); ctx.restore();
    for (const q of plan) {
      const e = ease(live(q)), fade = (1 - out) * (1 - clamp((c - q.s - 1.5) / 1)); if (e <= 0 || fade <= 0) continue;
      const qx = q.x + q.w * e, qy = q.y + q.h * e, gx = (v) => Math.floor((v - G / 2) / G) * G + G / 2;
      for (let y = gx(q.y - G) + G; y < qy + G; y += G) for (let x = gx(q.x - G) + G; x < qx + G; x += G) {
        const edge = Math.min(Math.abs(x - q.x), Math.abs(x - qx), Math.abs(y - q.y), Math.abs(y - qy)), a = .05 + .3 * Math.max(0, 1 - edge / 30) * fade;
        if (a > base(x, y)) { ctx.fillStyle = `rgba(255,255,255,${a})`; ctx.fillRect(x - .7, y - .7, 1.4, 1.4); }
      }
    }
    const home = new Map();
    for (const q of plan) {
      const d = ease(live(q)), glass = clamp((c - q.s - .75) / .4) * (1 - out);
      if (d <= 0) continue;
      const w = q.w * d, h = q.h * d;
      if (glass > 0) { // frosted glass with a title, like a real fence
        ctx.globalAlpha = glass; ctx.fillStyle = 'rgba(48,48,62,.62)'; ctx.beginPath(); ctx.roundRect(q.x, q.y, q.w, q.h, 12); ctx.fill();
        ctx.strokeStyle = 'rgba(255,255,255,.22)'; ctx.lineWidth = 1; ctx.stroke();
        ctx.fillStyle = '#fff'; ctx.font = '600 13px "Segoe UI Variable Text","Segoe UI",sans-serif'; ctx.fillText(q.name, q.x + 12, q.y + 19);
        const n = q.files.filter((i, j) => c > q.s + 1.25 + j * .13 + .55).length; ctx.fillStyle = 'rgba(255,255,255,.55)'; ctx.fillText(String(n), q.x + 18 + ctx.measureText(q.name).width, q.y + 19);
        for (let j = 0; j < q.cols * q.rows; j++) { // the cells light up in a wave
          const cx = q.x + 7 + (j % q.cols) * CELL, cy = q.y + HEAD + Math.floor(j / q.cols) * CELL, w8 = clamp((c - q.s - .85 - j * .035) / .3);
          ctx.strokeStyle = `rgba(${ACC},${.5 * w8 * (1 - clamp((c - q.s - 1.4 - j * .035) / .6)) + .06 * w8})`; ctx.beginPath(); ctx.roundRect(cx + 3, cy + 3, CELL - 6, CELL - 6, 6); ctx.stroke();
        }
        ctx.globalAlpha = 1;
      }
      if (d < 1 || glass === 0) { // the dashed outline being dragged, with a spark at the corner
        ctx.setLineDash([6, 5]); ctx.strokeStyle = `rgba(255,236,220,${.85 * (1 - out)})`; ctx.lineWidth = 1.5; ctx.beginPath(); ctx.roundRect(q.x, q.y, w, h, 10); ctx.stroke(); ctx.setLineDash([]);
        if (d < 1) spark(q.x + w, q.y + h, 20);
      }
      q.files.forEach((i, j) => home.set(i, [q, j]));
    }
    for (let i = 0; i < files.length; i++) {
      const f = files[i], fx = f.x + Math.sin(t * .5 + f.ph) * 6, fy = f.y + Math.cos(t * .4 + f.ph) * 5, h = home.get(i);
      const vis = clamp(c / .5) * (1 - clamp((c - (T - .45)) / .4));
      if (!h) { glyph(fx, fy, f.c, .75 * vis, 1.25); continue; }
      const [q, j] = h, tx = q.x + 7 + (j % q.cols) * CELL + CELL / 2, ty = q.y + HEAD + Math.floor(j / q.cols) * CELL + CELL / 2;
      const go = ease(clamp((c - q.s - 1.25 - j * .13) / .55)), back = ease(out), m = go * (1 - back);
      const x = fx + (tx - fx) * m, y = fy + (ty - fy) * m - Math.sin(Math.PI * go) * 26 * (1 - back);
      glyph(x, y, f.c, (.75 + .25 * m) * vis, 1.25 - .1 * m);
      const land = c - q.s - 1.25 - j * .13 - .55; if (land > 0 && land < .35) spark(tx, ty, 16, (1 - land / .35) * .8);
    }
    running = !still && visible && !document.hidden;
    if (running) requestAnimationFrame(frame);
  }
  const start = () => { if (!running && !still && visible && !document.hidden) { running = true; requestAnimationFrame(frame); } };
  size();
  addEventListener('resize', () => { size(); if (still) frame(0); });
  if (still) frame(0);
  else {
    new IntersectionObserver(([e]) => { visible = e.isIntersecting; start(); }).observe(cv);
    document.addEventListener('visibilitychange', start);
    start();
  }
  addEventListener('load', () => { size(); if (still) frame(0); }); // fonts and images can move things
}
