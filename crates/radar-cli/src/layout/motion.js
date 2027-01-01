// The motion of the layout page (layout.html), with GSAP. The page is whole without this file, and nothing here changes
// what an edit does: each change is made at once by the page, then drawn from where things stood on the screen.
(() => {
'use strict';
const { gsap, Flip } = window;
if (!gsap || !Flip) return;
// not lazy: the first step is on the page at once, not a tick later
gsap.defaults({ overwrite: 'auto', lazy: false });

const $ = id => document.getElementById(id);
const shown = el => !!el && el.getClientRects().length > 0;
// back to what the page wrote: no style of ours, nor an empty attribute
const neat = el => { if (el.getAttribute('style') === '') el.removeAttribute('style'); };
const rest = (el, props) => { gsap.set(el, { clearProps: props }); neat(el); };

const rules = document.createElement('style');
rules.textContent = `
/* what shrinks under the pointer keeps the room it had: let go at its edge is still a click on it */
[data-held]::after{content:"";position:absolute;inset:calc(-4.4% - 1px);z-index:-1}
[data-held=wide]::after{inset:-3px}
/* a fold is shut at once for the page, its text stays in sight while it closes */
details[data-fold]::details-content{content-visibility:visible}`;
document.head.append(rules);

// ---- press: buttons, chips, checkboxes and the labels holding one
let held = null;
function pressable(t) {
  const hit = t.closest?.('button,label,input[type=checkbox]'), el = hit && (hit.closest('label') || hit);
  if (!el || el.disabled || el.querySelector(':disabled')) return null;
  return el.tagName !== 'LABEL' || el.querySelector('[type=checkbox]') ? el : null;
}
const sign = el => el.tagName + JSON.stringify({ ...el.dataset, ...el.querySelector('input')?.dataset });
function press(el) {
  const w = el.offsetWidth, wide = w > 160;
  // the first step at once, so that the quickest tap is seen
  gsap.to(el, { scale: wide ? 1 - 4 / w : .92, duration: .1, ease: 'power3.out' }).time(.02);
  el.dataset.held = wide ? 'wide' : '';
}
function settled(el) {
  delete el.dataset.held;
  rest(el, 'transform');
  if (held?.el === el) held = null;
}
function release() {
  if (!held?.down) return;
  held.down = false;
  spring(held.el);
}
const spring = el => gsap.to(el, { scale: 1, duration: .45, ease: 'elastic.out(1, 0.45)', onComplete: settled, onCompleteParams: [el] });
// a piece taken hold of on its way stays under the pointer: the browser starts a drag only if what was pressed is still there
const flying = new Set();
let caught = null;
function letGo() {
  const el = caught;
  caught = null;
  if (el) gsap.to(el, { x: 0, y: 0, ...el !== held?.el && { scale: 1 }, duration: .28, ease: 'power3.out', onComplete: () => el === held?.el || rest(el, 'transform') });
}
document.addEventListener('pointerdown', e => {
  release();
  letGo();
  caught = e.button === 0 && [...flying].find(el => el.contains(e.target)) || null;
  if (caught) gsap.killTweensOf(caught, 'x,y,scale');
  const el = e.button === 0 && pressable(e.target);
  if (!el) return;
  held = { el, down: true, sign: sign(el), x: e.clientX, y: e.clientY };
  press(el);
}, true);
for (const on of ['pointerup', 'pointercancel', 'dragstart']) document.addEventListener(on, () => { release(); letGo(); }, true);
document.addEventListener('pointerout', e => { if (held?.down && !held.el.contains(e.relatedTarget)) release(); }, true);
window.addEventListener('blur', () => { release(); letGo(); });
// the page drew the pressed one anew: the one in its place goes on from the same size
function rehome() {
  if (!held || held.el.isConnected) return;
  const same = [...document.querySelectorAll(held.el.tagName)].find(el => sign(el) === held.sign);
  const el = held.sign.endsWith('{}') || !same ? pressable(document.elementFromPoint(held.x, held.y) || document) : same;
  if (!el || !shown(el)) return held = null;
  held.el = el;
  gsap.set(el, { scale: held.scale });
  if (held.down) press(el);
  else { el.dataset.held = el.offsetWidth > 160 ? 'wide' : ''; spring(el); }
}

// ---- the lane, the mini panel's rows and the two libraries: drawn anew by the page, each piece glides from where it was
const BOXES = ['lane', 'order', 'lib', 'bandlib'];
// the pieces of a box; the picks of a group stand in a div of their own
const pieces = box => [...box.children].flatMap(c =>
  !c.draggable && c.matches('div') && c.querySelector(':scope>button,:scope>label') ? [...c.children] : [c]).filter(el => el !== held?.el);
// what a piece is known by over a redraw: its field, or the figures of a column, else its words without its number
function words(el) {
  const known = el.dataset.f || el.dataset.band;
  if (known) return [known];
  const cells = [...el.querySelectorAll('[data-cell]')].map(c => c.textContent).filter(Boolean);
  const dyes = [...el.querySelectorAll('[data-dye]')].map(c => c.dataset.dye);
  return [...dyes, ...cells.length ? cells : [el.title || el.textContent.replace(/^\d+|\d+$/g, '')]];
}
const place = box => { const r = box.getBoundingClientRect(); return [r.left + scrollX, r.top + scrollY]; };
const unnamed = list => list.forEach(el => delete el.dataset.flipId);
function before() {
  if (held) held.scale = +gsap.getProperty(held.el, 'scale');
  return BOXES.map($).filter(shown).map(box => {
    const list = pieces(box);
    list.forEach((el, i) => el.dataset.flipId = box.id + i);
    // simple: nothing here is turned, and measuring for that costs 40 ms a redraw
    const state = Flip.getState(list, { props: 'opacity', simple: true });
    unnamed(list);
    return { box, list, state, names: list.map(words), at: place(box) };
  });
}
function after(was) {
  rehome();
  for (const { box, list: old, state, names, at } of was) {
    const list = shown(box) ? pieces(box) : [];
    // nothing to come from (the first draw), or not drawn anew
    if (!list.length || !old.length || list.every(el => old.includes(el))) continue;
    const free = new Set(names.keys());
    list.forEach((el, n) => {
      const mine = words(el), i = [...free].find(i => names[i].some(w => mine.includes(w)));
      free.delete(i);
      el.dataset.flipId = box.id + (i ?? '+' + n);
      // the page's own fade of these would lag behind each step
      el.style.transition = 'none';
      flying.add(el);
    });
    // a box the redraw moved takes its pieces along: they glide inside it only
    const now = place(box);
    box.style.transform = `translate(${at[0] - now[0]}px,${at[1] - now[1]}px)`;
    Flip.from(state, {
      targets: list, simple: true, scale: true, prune: true, clearProps: false, duration: .28, ease: 'power3.out',
      onEnter: els => gsap.from(els, { scale: .8, opacity: 0, duration: .28, ease: 'back.out(1.7)' }),
      onComplete: () => list.forEach(el => {
        flying.delete(el);
        rest(el, el === held?.el || el === caught ? 'opacity,transition' : 'opacity,transition,transform');
      }),
    });
    rest(box, 'transform');
    unnamed(list);
  }
  neat(document.body); // Flip measures with it
}
// an edit goes through whatever its motion trips over
const attempt = (f, x) => { try { return f(x); } catch (err) { console.warn(err); } };
let inside = false;
for (const name of ['draw', 'drawLane', 'drawMini']) {
  const real = window[name];
  if (typeof real !== 'function') continue;
  window[name] = function (...args) {
    if (inside) return real.apply(this, args);
    const was = attempt(before);
    inside = true;
    try { return real.apply(this, args); } finally {
      inside = false;
      if (was) attempt(after, was);
    }
  };
}

// ---- a choice of a few: the thumb glides from the old one. It is there only on the way; at rest the chosen button is
// its own thumb, as the page draws it
const thumbs = new Map();
const ON = '.on,[aria-pressed=true],[aria-checked=true],[aria-selected=true]';
const box = b => ({ x: b.offsetLeft, y: b.offsetTop, width: b.offsetWidth, height: b.offsetHeight });
function bare(t) {
  if (!t.on) return;
  t.on.style.background = t.on.style.boxShadow = '';
  t.on.offsetWidth; // its ground is back before a fade of it could start
  rest(t.on, 'transition');
  t.on = null;
}
function landed(t) {
  bare(t);
  if (!t.ghost) return;
  gsap.killTweensOf(t.ghost);
  rest(t.ghost.parentNode || t.ghost, 'position,isolation,overflow,overflowClipMargin');
  t.ghost.remove();
  t.ghost = null;
}
function glide(seg) {
  const key = seg.id || seg, buttons = [...seg.querySelectorAll('button')], to = buttons.findIndex(b => b.matches(ON));
  const t = thumbs.get(key) || { to }, from = buttons[t.to], on = buttons[to];
  thumbs.set(key, t);
  if (t.to === to && (!t.ghost || t.ghost.parentNode === seg)) return;
  t.to = to;
  if (!on || !from && !t.ghost || !shown(seg)) return landed(t);
  bare(t);
  t.on = on;
  seg.style.position = 'relative';
  seg.style.isolation = 'isolate';
  // swinging past the last place it stays in its track, but for its shadow
  seg.style.overflow = 'clip';
  seg.style.overflowClipMargin = '1px';
  on.style.transition = 'none';
  if (!t.ghost) {
    const look = getComputedStyle(on);
    t.ghost = document.createElement('i');
    t.ghost.style.cssText = `position:absolute;left:0;top:0;z-index:-1;background:${look.backgroundColor};box-shadow:${look.boxShadow};border-radius:${look.borderRadius}`;
    gsap.set(t.ghost, box(from));
  }
  if (t.ghost.parentNode !== seg) seg.append(t.ghost);
  on.style.background = on.style.boxShadow = 'none';
  gsap.to(t.ghost, { ...box(on), duration: .22, ease: 'back.out(1.4)', onComplete: landed, onCompleteParams: [t] });
}

// ---- folds: the page opens and shuts them itself, at once; the height follows
const heights = new WeakMap();
document.addEventListener('click', e => {
  const d = e.target.closest?.('summary')?.parentElement;
  if (d?.matches('details')) heights.set(d, d.offsetHeight);
}, true);
function fold(d) {
  const from = heights.get(d);
  if (!heights.delete(d)) return;
  const free = () => { delete d.dataset.fold; rest(d, 'maxHeight,overflow'); };
  gsap.killTweensOf(d, 'maxHeight');
  free();
  const to = d.offsetHeight;
  d.dataset.fold = '';
  d.style.overflow = 'hidden';
  gsap.fromTo(d, { maxHeight: from + 'px' }, { maxHeight: to + 'px', duration: .22, ease: 'power3.out', onComplete: free });
}

// ---- 保存: what came of it
const heard = () => { const say = $('say'); return say ? say.className + say.textContent : ''; };
let asked = false, last = heard();
document.addEventListener('click', e => { if (e.target.closest?.('#save')) asked = true; }, true);
document.addEventListener('keydown', e => { if ((e.ctrlKey || e.metaKey) && e.key === 's') asked = true; }, true);
function tell(say) {
  const now = heard(), news = asked || now !== last, ok = say.matches('.ok');
  last = now;
  if (!news || !ok && !say.matches('.bad')) return;
  asked = false;
  const onComplete = () => rest(say, 'transform,opacity');
  if (!ok) {
    gsap.to(say, { keyframes: [-7, 6, -4, 2, 0].map(x => ({ x, opacity: 1, duration: .08, ease: 'sine.inOut' })), onComplete });
    return;
  }
  gsap.fromTo(say, { x: 12, opacity: 0 }, { x: 0, opacity: 1, duration: .28, ease: 'power3.out', onComplete });
  const save = $('save');
  if (save) gsap.to(save, { keyframes: [{ scale: .96, duration: .04 }, { scale: 1, duration: .32, ease: 'back.out(3)' }], onComplete: settled, onCompleteParams: [save] });
}

// before the next frame is drawn, whoever made the change
const look = () => document.querySelectorAll('.seg').forEach(glide);
look();
new MutationObserver(records => attempt(() => {
  look();
  for (const r of records) if (r.attributeName === 'open') fold(r.target);
  const say = $('say');
  if (say && records.some(r => r.target === say)) tell(say);
})).observe(document.body, { subtree: true, childList: true, attributeFilter: ['class', 'open', 'aria-pressed', 'aria-checked', 'aria-selected'] });
})();
