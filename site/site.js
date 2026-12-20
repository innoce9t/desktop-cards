// My Fences page: the hero animation, the copy button and the little desktop you can try. The page reads fine without it.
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
  say('Drag on the desktop to draw a fence');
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
  say(n ? `“${f.name}” holds ${n} ${n === 1 ? 'file' : 'files'} now. Drag it by its title` : 'An empty fence. Draw one around some files');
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
  say(id === 'hide' ? (on ? 'Hidden. Press Hide again to bring them back' : 'Back where they were') : on ? 'Names and icons are covered. Point at a fence to see it' : 'Everything is readable again');
}
for (const b of document.querySelectorAll('[data-do]')) b.addEventListener('click', () => act(b.dataset.do));
scatter();
let width = desk.clientWidth;
addEventListener('resize', () => { if (desk.clientWidth !== width) { width = desk.clientWidth; scatter(); } });

// ---- Hero: a spark runs along the wire into the icon, lights its three panes, and leaves on the other side.
{
  const main = document.querySelector('main'), cv = document.querySelector('.wire'), ctx = cv.getContext('2d');
  const tile = document.querySelector('.tile'), panes = [...tile.querySelectorAll('.pane')];
  const still = matchMedia('(prefers-reduced-motion: reduce)').matches;
  const ACC = [255, 180, 135];
  let W = 0, H = 0, ix = 0, iy = 0, half = 0, inL = [], outR = [], sparks = [], visible = true;
  const bez = (a, b, c, d, n = 160) => Array.from({ length: n + 1 }, (_, i) => { const t = i / n, u = 1 - t; return [u*u*u*a[0] + 3*u*u*t*b[0] + 3*u*t*t*c[0] + t*t*t*d[0], u*u*u*a[1] + 3*u*u*t*b[1] + 3*u*t*t*c[1] + t*t*t*d[1]]; });
  function size() {
    const r = main.getBoundingClientRect(), k = tile.getBoundingClientRect(), dpr = Math.min(2, devicePixelRatio || 1);
    W = cv.clientWidth; H = cv.clientHeight; cv.width = W * dpr; cv.height = H * dpr; ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ix = k.left - r.left + k.width / 2; iy = k.top - r.top + k.height / 2; half = k.width / 2;
    inL = bez([-30, iy + 230], [ix * .45, iy + 210], [ix - half * 2.2, iy + 30], [ix - half * .6, iy + 6]);
    outR = bez([ix + half * .6, iy - 6], [ix + half * 2.4, iy - 40], [W - (W - ix) * .45, iy - 170], [W + 30, iy - 190]);
  }
  const line = (pts, a) => { ctx.beginPath(); pts.forEach(([x, y], i) => (i ? ctx.lineTo(x, y) : ctx.moveTo(x, y))); ctx.strokeStyle = `rgba(${ACC},${a})`; ctx.lineWidth = 1.4; ctx.stroke(); };
  function spark(pts, p) { // a bright head with a fading tail
    const n = pts.length - 1, head = Math.min(n, Math.floor(p * n));
    for (let i = Math.max(0, head - 28); i < head; i++) { const q = 1 - (head - i) / 28; ctx.beginPath(); ctx.moveTo(...pts[i]); ctx.lineTo(...pts[i + 1]); ctx.strokeStyle = `rgba(255,236,220,${q * .9})`; ctx.lineWidth = 1 + q * 2.2; ctx.stroke(); }
    const [x, y] = pts[head], g = ctx.createRadialGradient(x, y, 0, x, y, 26);
    g.addColorStop(0, 'rgba(255,250,240,1)'); g.addColorStop(.18, `rgba(${ACC},.85)`); g.addColorStop(1, `rgba(${ACC},0)`);
    ctx.fillStyle = g; ctx.beginPath(); ctx.arc(x, y, 26, 0, 7); ctx.fill();
  }
  function dots() { // the dotted floor, fading away from the icon
    const R = Math.max(W, H) * .55;
    for (let y = 9; y < H; y += 18) for (let x = 9 + ((W / 2) % 18); x < W; x += 18) {
      const d = Math.hypot(x - ix, y - iy) / R; if (d > 1) continue;
      ctx.fillStyle = `rgba(255,255,255,${.07 * (1 - d)})`; ctx.fillRect(x, y, 1.2, 1.2);
    }
  }
  const CYCLE = 5.2, ease = (t) => t * t * (3 - 2 * t);
  let tx = 0, ty = 0, rx = 0, ry = 0, last = -1;
  addEventListener('pointermove', (e) => { const k = tile.getBoundingClientRect(); tx = Math.max(-1, Math.min(1, (e.clientX - k.left - k.width / 2) / 400)); ty = Math.max(-1, Math.min(1, (e.clientY - k.top - k.height / 2) / 300)); }, { passive: true });
  function frame(ms) {
    const t = ms / 1000, c = (t % CYCLE), cyc = Math.floor(t / CYCLE);
    ctx.clearRect(0, 0, W, H); dots();
    const glowLine = .4 + .12 * Math.sin(t * 1.3); line(inL, glowLine); line(outR, glowLine * .8);
    if (c < 1.5) spark(inL, ease(c / 1.5));                   // in from the left
    if (c >= 2.05 && c < 3.25) spark(outR, ease((c - 2.05) / 1.2)); // and out to the right
    if (cyc !== last && c >= 1.5) { last = cyc; for (let i = 0; i < 34; i++) sparks.push({ x: ix + (Math.random() - .5) * half * 1.3, y: iy - half * .55 + Math.random() * half * .9, vx: (Math.random() - .5) * 40, vy: -40 - Math.random() * 90, b: t + Math.random() * .4, life: .9 + Math.random() * 1.1 }); }
    sparks = sparks.filter((s) => t < s.b + s.life);
    for (const s of sparks) { const a = t - s.b; if (a < 0) continue; const k = a / s.life; ctx.fillStyle = `rgba(${k < .3 ? '255,226,200' : ACC},${(1 - k) * .9})`; ctx.fillRect(s.x + s.vx * a, s.y + s.vy * a - 30 * a * a, 1.8, 1.8); }
    const charge = (d) => (c < 1.5 + d ? 0 : c < 1.75 + d ? (c - 1.5 - d) / .25 : Math.exp(-(c - 1.75 - d) / 1.2));
    panes.forEach((p, i) => p.style.setProperty('--c', charge(i * .14).toFixed(3)));
    tile.style.setProperty('--g', charge(.1).toFixed(3));
    rx += (ty * -9 - rx) * .06; ry += (tx * 12 - ry) * .06;
    tile.style.setProperty('--rx', `${(rx + Math.sin(t * .9) * 2.5).toFixed(2)}deg`); tile.style.setProperty('--ry', `${(ry + Math.sin(t * .7) * 4).toFixed(2)}deg`);
    tile.style.translate = `0 ${(Math.sin(t * 1.4) * 5).toFixed(1)}px`;
    if (visible && !document.hidden) requestAnimationFrame(frame);
  }
  size();
  if (still) { dots(); line(inL, .4); line(outR, .35); panes.forEach((p) => p.style.setProperty('--c', '.85')); }
  else {
    addEventListener('resize', size);
    new IntersectionObserver(([e]) => { const was = visible; visible = e.isIntersecting; if (visible && !was) requestAnimationFrame(frame); }).observe(cv);
    document.addEventListener('visibilitychange', () => { if (!document.hidden && visible) requestAnimationFrame(frame); });
    requestAnimationFrame(frame);
  }
  addEventListener('load', size); // fonts and images can move the icon
}
