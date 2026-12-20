// My Fences page: the copy button and the little desktop you can try. The page reads fine without it.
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
