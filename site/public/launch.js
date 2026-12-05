// Rivet launch page motion. Everything here is decoration on top of a page that
// already reads and works without it; reduced motion and the Motion toggle stop it.
(() => {
  'use strict';
  const doc = document.documentElement;
  const reduceMQ = matchMedia('(prefers-reduced-motion: reduce)');
  const fine = matchMedia('(hover: hover) and (pointer: fine)');
  const $ = (s, r = document) => r.querySelector(s);
  const $$ = (s, r = document) => [...r.querySelectorAll(s)];
  const clamp = (v, a, b) => Math.min(b, Math.max(a, v));
  let paused = false;
  try { paused = localStorage.getItem('rivet-launch-motion') === 'off'; } catch {}
  const motionOn = () => !reduceMQ.matches && !paused;
  const syncMotion = () => {
    doc.classList.toggle('motion-on', motionOn());
    doc.classList.toggle('motion-off', !motionOn());
  };
  syncMotion();
  reduceMQ.addEventListener('change', syncMotion);

  // Motion toggle (pauses every looping animation: WCAG 2.2.2)
  const pauseBtn = document.createElement('button');
  pauseBtn.type = 'button';
  pauseBtn.className = 'motion-pause';
  pauseBtn.textContent = 'Motion';
  pauseBtn.setAttribute('aria-label', 'Pause motion');
  pauseBtn.setAttribute('aria-pressed', String(paused));
  pauseBtn.addEventListener('click', () => {
    paused = !paused;
    pauseBtn.setAttribute('aria-pressed', String(paused));
    try { localStorage.setItem('rivet-launch-motion', paused ? 'off' : 'on'); } catch {}
    syncMotion();
  });
  $('.top-actions').prepend(pauseBtn);

  // ---------- split text ----------
  function split(el) {
    const text = el.textContent.replace(/\s+/g, ' ').trim();
    const sr = document.createElement('span');
    sr.className = 'sr-only';
    sr.textContent = text;
    const vis = document.createElement('span');
    vis.setAttribute('aria-hidden', 'true');
    let i = 0;
    for (const word of text.split(' ')) {
      const w = document.createElement('span');
      w.style.whiteSpace = 'nowrap';
      w.style.display = 'inline-block';
      for (const c of word) {
        const s = document.createElement('span');
        s.className = 'ch';
        s.style.setProperty('--i', i++);
        s.textContent = c;
        w.append(s);
      }
      vis.append(w, ' ');
    }
    el.replaceChildren(sr, vis);
    return $$('.ch', vis);
  }
  $$('.split-in').forEach(split);
  const fields = $$('[data-weightfield]').map(el => ({ el, chars: split(el), active: false }));

  const io = new IntersectionObserver(entries => {
    for (const e of entries) if (e.isIntersecting) { e.target.classList.add('in'); io.unobserve(e.target); }
  }, { threshold: .15 });
  $$('.split-in').forEach(el => io.observe(el));

  // ---------- hero wordmark: plates drawn, then riveted ----------
  const mark = $('.wordmark');
  $$('.pl', mark).forEach((p, i) => p.style.setProperty('--i', i));
  const RIVETS = [[13,13],[60,13],[13,79],[13,134],[90,134],[133,8],[133,132],[172,10],[213,132],[254,10],[293,13],[354,13],[340,70],[293,127],[354,127],[394,13],[486,13],[440,132]];
  const NS = 'http://www.w3.org/2000/svg';
  const rg = $('.rivets', mark);
  RIVETS.forEach(([x, y], i) => {
    const g = document.createElementNS(NS, 'g');
    g.style.setProperty('--i', i);
    const ring = document.createElementNS(NS, 'circle');
    ring.setAttribute('class', 'ring'); ring.setAttribute('cx', x); ring.setAttribute('cy', y); ring.setAttribute('r', 6);
    ring.style.setProperty('--i', i);
    const rv = document.createElementNS(NS, 'circle');
    rv.setAttribute('class', 'rv'); rv.setAttribute('cx', x); rv.setAttribute('cy', y); rv.setAttribute('r', 8);
    const hole = document.createElementNS(NS, 'circle');
    hole.setAttribute('class', 'rv-hole'); hole.setAttribute('cx', x); hole.setAttribute('cy', y); hole.setAttribute('r', 2.6);
    g.append(rv, hole);
    rg.append(ring, g);
  });
  const fire = () => { mark.classList.remove('go'); void mark.getBoundingClientRect(); mark.classList.add('go'); };
  document.fonts.ready.then(() => requestAnimationFrame(fire));
  mark.addEventListener('click', () => motionOn() && fire());

  // ---------- hero folder field (3D, pointer + scroll parallax) ----------
  const field = $('.hero-field');
  const COLORS = ['var(--f1)', 'var(--f2)', 'var(--f3)', 'var(--f4)'];
  let seed = 7;
  const rand = () => (seed = (seed * 16807) % 2147483647) / 2147483647;
  const folders = [];
  for (let i = 0; i < 22; i++) {
    const f = document.createElement('div');
    f.className = 'fo';
    const z = -900 + rand() * 1100;
    const o = { el: f, x: rand() * 100, y: rand() * 100, z, r: -25 + rand() * 50, d: .2 + (z + 900) / 1100 };
    f.style.setProperty('--c', COLORS[i % 4]);
    f.style.setProperty('--s', `${70 + rand() * 90}px`);
    f.innerHTML = '<i class="b"></i><i class="p"></i><i class="f"></i>';
    // keep the centre band clear for the wordmark
    if (o.y > 30 && o.y < 70 && o.x > 18 && o.x < 82) o.y = o.y < 50 ? o.y - 22 : o.y + 22;
    if (o.y < 22 && o.x > 55) o.y += 24; // keep the header actions clear
    field.append(f);
    folders.push(o);
  }
  let px = 0, py = 0, tx = 0, ty = 0;
  const placeFolders = (t = 0) => {
    const sy = scrollY;
    for (const o of folders) {
      const bob = motionOn() ? Math.sin(t / 1600 + o.x) * 10 : 0;
      o.el.style.setProperty('--x', `calc(${o.x}vw + ${px * 40 * o.d}px)`);
      o.el.style.setProperty('--y', `calc(${o.y}vh + ${py * 30 * o.d - sy * o.d * .6 + bob}px)`);
      o.el.style.setProperty('--z', `${o.z + (motionOn() ? sy * o.d * .5 : 0)}px`);
      o.el.style.setProperty('--r', `${o.r + px * 8 * o.d + (motionOn() ? sy * .02 * o.d : 0)}deg`);
    }
  };
  placeFolders();

  // ---------- pointer layer ----------
  const cursor = $('.cursor');
  let cx = innerWidth / 2, cy = innerHeight / 2, rx = cx, ry = cy, lastMove = 0;
  addEventListener('pointermove', e => {
    if (e.pointerType !== 'mouse') return;
    cx = e.clientX; cy = e.clientY; lastMove = performance.now();
    tx = (e.clientX / innerWidth - .5) * 2; ty = (e.clientY / innerHeight - .5) * 2;
    const hot = e.target.closest('a,button,.chip-file,.wordmark');
    cursor.classList.toggle('big', !!hot);
  }, { passive: true });

  // magnetic buttons
  $$('.magnetic').forEach(b => {
    b.addEventListener('pointermove', e => {
      if (!motionOn() || e.pointerType !== 'mouse') return;
      const r = b.getBoundingClientRect();
      b.style.translate = `${(e.clientX - r.left - r.width / 2) * .22}px ${(e.clientY - r.top - r.height / 2) * .3}px`;
    });
    b.addEventListener('pointerleave', () => { b.style.translate = ''; });
  });

  // module tilt + spotlight
  $$('.tilt').forEach(c => {
    c.addEventListener('pointermove', e => {
      const r = c.getBoundingClientRect();
      const x = (e.clientX - r.left) / r.width, y = (e.clientY - r.top) / r.height;
      c.style.setProperty('--mx', `${x * 100}%`); c.style.setProperty('--my', `${y * 100}%`);
      if (motionOn() && e.pointerType === 'mouse') { c.style.setProperty('--ry', `${(x - .5) * 14}deg`); c.style.setProperty('--rx', `${(.5 - y) * 12}deg`); }
    });
    c.addEventListener('pointerleave', () => { c.style.setProperty('--rx', '0deg'); c.style.setProperty('--ry', '0deg'); });
  });

  // ---------- belts: seamless loop + scroll-velocity skew ----------
  $$('.belt-track').forEach(t => { t.innerHTML += t.innerHTML; $$(':scope > *', t).slice(t.children.length / 2).forEach(n => n.setAttribute('aria-hidden', 'true')); });
  const belts = $$('.belt');
  let lastY = scrollY, skew = 0;

  // ---------- header + scrollspy ----------
  const top = $('.top');
  const navLinks = $$('.top nav a');
  const spy = new IntersectionObserver(entries => {
    for (const e of entries) if (e.isIntersecting) {
      navLinks.forEach(a => a.setAttribute('aria-current', String(a.hash === '#' + e.target.id)));
    }
  }, { rootMargin: '-45% 0px -50% 0px' });
  navLinks.forEach(a => { const s = $(a.hash); if (s) spy.observe(s); });

  // ---------- pinned story ----------
  const story = $('.story'), pin = $('.story-pin');
  const heads = $$('.sh', story), steps = $$('.story-steps li', story);
  let sp = 0, spTarget = 0, lastStep = -1;
  const storyTarget = () => {
    const r = story.getBoundingClientRect();
    return clamp(-r.top / (r.height - innerHeight), 0, 1);
  };
  const paintStory = () => {
    const k6 = sp * 6;
    for (let k = 1; k <= 5; k++) pin.style.setProperty('--s' + k, clamp((k6 - k) / .6, 0, 1).toFixed(4));
    const step = clamp(Math.floor(k6), 0, 5);
    if (step !== lastStep) {
      heads.forEach((h, i) => { h.classList.toggle('on', i === step); h.classList.toggle('past', i < step); });
      steps.forEach((s, i) => s.classList.toggle('on', i === step));
      lastStep = step;
    }
  };

  // ---------- weight fields ----------
  const fio = new IntersectionObserver(es => es.forEach(e => {
    const f = fields.find(f => f.el === e.target); if (f) f.active = e.isIntersecting;
  }));
  fields.forEach(f => fio.observe(f.el));
  const paintFields = t => {
    const idle = performance.now() - lastMove > 1800 || !fine.matches;
    for (const f of fields) {
      if (!f.active) continue;
      f.chars.forEach((c, i) => {
        let w;
        if (!motionOn()) w = f.el.classList.contains('finale-word') ? 700 : 560;
        else if (idle) w = 520 + 360 * Math.max(0, Math.sin(t / 700 - i * .35)) ** 3;
        else {
          const r = c.getBoundingClientRect();
          const d = Math.hypot(r.left + r.width / 2 - cx, r.top + r.height / 2 - cy);
          w = 330 + 570 * Math.exp(-(d * d) / (2 * 120 * 120));
        }
        c.style.setProperty('--wght', w.toFixed(0));
      });
    }
  };

  // ---------- frame loop ----------
  let wmTilt = 0;
  function frame(t) {
    const y = scrollY;
    // header
    top.classList.toggle('condensed', y > 40);
    // folders + pointer smoothing
    px += (tx - px) * .06; py += (ty - py) * .06;
    if (motionOn()) placeFolders(t);
    // wordmark tilt toward pointer
    if (motionOn() && fine.matches) {
      wmTilt += ((performance.now() - lastMove < 3000 ? 1 : 0) - wmTilt) * .05;
      mark.style.transform = `perspective(1200px) rotateY(${px * 9 * wmTilt}deg) rotateX(${-py * 7 * wmTilt}deg)`;
    } else mark.style.transform = '';
    // belts
    const v = y - lastY; lastY = y;
    skew += (clamp(v * .35, -14, 14) - skew) * .12;
    if (!motionOn()) skew = 0;
    belts.forEach((b, i) => b.style.setProperty('--skew', `${(i ? -skew : skew).toFixed(2)}deg`));
    // story
    spTarget = storyTarget();
    sp = motionOn() ? sp + (spTarget - sp) * .14 : spTarget;
    paintStory();
    // cursor
    rx += (cx - rx) * .2; ry += (cy - ry) * .2;
    cursor.style.transform = `translate(${rx}px, ${ry}px)`;
    paintFields(t);
    requestAnimationFrame(frame);
  }
  requestAnimationFrame(frame);

  // ---------- playground ----------
  const log = $('.play-log');
  const pfs = $$('.pf');
  const counts = new Map(pfs.map(p => [p, 0]));
  let held = null, drag = null, hoverTimer = 0;
  const say = m => { log.textContent = m; };
  const burst = (x, y) => {
    if (!motionOn()) return;
    for (let i = 0; i < 3; i++) {
      const b = document.createElement('i');
      b.className = 'drop-burst';
      b.style.left = x + 'px'; b.style.top = y + 'px';
      document.body.append(b);
      b.animate([{ scale: 1, opacity: 1 }, { scale: 9 + i * 4, opacity: 0 }], { duration: 650 + i * 120, delay: i * 60, easing: 'cubic-bezier(.16,1,.3,1)', fill: 'backwards' }).finished.then(() => b.remove());
    }
  };
  const dropOn = (chip, folder) => {
    counts.set(folder, counts.get(folder) + 1);
    $('.pf-count', folder).textContent = `${counts.get(folder)} dropped`;
    chip.classList.add('gone'); chip.classList.remove('held'); chip.setAttribute('aria-pressed', 'false');
    const r = folder.getBoundingClientRect();
    burst(r.left + r.width / 2, r.top + r.height / 2);
    if (motionOn()) folder.animate([{ scale: 1 }, { scale: 1.12 }, { scale: 1 }], { duration: 500, easing: 'cubic-bezier(.34,1.56,.64,1)' });
    say(`Moved ${chip.dataset.file} to ${folder.dataset.name}.`);
    held = null;
  };
  const clearHot = () => pfs.forEach(p => p.classList.remove('hot', 'spring'));
  $$('.chip-file').forEach(chip => {
    chip.setAttribute('aria-pressed', 'false');
    chip.addEventListener('click', () => {
      if (chip.dataset.dragged) { delete chip.dataset.dragged; return; }
      $$('.chip-file.held').forEach(c => { if (c !== chip) { c.classList.remove('held'); c.setAttribute('aria-pressed', 'false'); } });
      const on = !chip.classList.contains('held');
      chip.classList.toggle('held', on); chip.setAttribute('aria-pressed', String(on));
      held = on ? chip : null;
      say(on ? `Picked up ${chip.dataset.file}. Choose a folder to drop it in.` : `Put ${chip.dataset.file} down.`);
    });
    chip.addEventListener('pointerdown', e => {
      if (e.button !== 0) return;
      const r = chip.getBoundingClientRect();
      drag = { chip, sx: e.clientX, sy: e.clientY, ox: e.clientX - r.left, oy: e.clientY - r.top, w: r.width, live: false, vx: 0, x: r.left, y: r.top };
      chip.setPointerCapture(e.pointerId);
    });
    chip.addEventListener('pointermove', e => {
      if (!drag || drag.chip !== chip) return;
      if (!drag.live && Math.hypot(e.clientX - drag.sx, e.clientY - drag.sy) < 5) return;
      if (!drag.live) { drag.live = true; chip.style.width = drag.w + 'px'; chip.classList.add('dragging'); }
      const nx = e.clientX - drag.ox, ny = e.clientY - drag.oy;
      drag.vx = drag.vx * .6 + (nx - drag.x) * .4; drag.x = nx; drag.y = ny;
      chip.style.left = nx + 'px'; chip.style.top = ny + 'px';
      chip.style.rotate = motionOn() ? `${clamp(drag.vx * 1.2, -18, 18)}deg` : '';
      const over = document.elementFromPoint(e.clientX, e.clientY)?.closest('.pf');
      if (over !== drag.over) {
        clearHot(); clearTimeout(hoverTimer); drag.over = over;
        if (over) { over.classList.add('hot'); hoverTimer = setTimeout(() => over.classList.add('spring'), 600); }
      }
    });
    const end = e => {
      if (!drag || drag.chip !== chip) return;
      clearTimeout(hoverTimer);
      if (drag.live) {
        chip.dataset.dragged = '1';
        chip.classList.remove('dragging'); chip.style.cssText = '';
        const over = drag.over;
        clearHot();
        if (over && e.type === 'pointerup') dropOn(chip, over);
        else say(`${chip.dataset.file} went back.`);
      }
      drag = null;
    };
    chip.addEventListener('pointerup', end);
    chip.addEventListener('pointercancel', end);
  });
  pfs.forEach(p => p.addEventListener('click', () => {
    if (held) dropOn(held, p);
    else say(`${p.dataset.name}: pick up a file first.`);
  }));
  $('[data-play-reset]').addEventListener('click', () => {
    $$('.chip-file').forEach(c => c.classList.remove('gone', 'held'));
    pfs.forEach(p => { counts.set(p, 0); $('.pf-count', p).textContent = '0 dropped'; });
    held = null; say('Everything is back where it started.');
  });

  // ---------- themes (circular view transition from the click) ----------
  const NAMES = { graphite: 'Graphite', daylight: 'Daylight', oled: 'OLED', contrast: 'High contrast' };
  const META = { graphite: '#151715', daylight: '#f5f5ef', oled: '#000000', contrast: '#000000' };
  const setTheme = name => {
    doc.dataset.theme = name;
    $('.theme-name').textContent = NAMES[name];
    $$('[data-set-theme]').forEach(b => b.setAttribute('aria-pressed', String(b.dataset.setTheme === name)));
    $('meta[name=theme-color]').content = META[name];
    try { localStorage.setItem('rivet-launch-theme', name); } catch {}
  };
  setTheme(doc.dataset.theme in NAMES ? doc.dataset.theme : 'graphite');
  $$('[data-set-theme]').forEach(b => b.addEventListener('click', e => {
    const name = b.dataset.setTheme;
    $('#themes').hidePopover?.();
    if (!document.startViewTransition || !motionOn()) return setTheme(name);
    const x = e.clientX || innerWidth / 2, y = e.clientY || innerHeight / 2;
    const end = Math.hypot(Math.max(x, innerWidth - x), Math.max(y, innerHeight - y));
    document.startViewTransition(() => setTheme(name)).ready.then(() => {
      doc.animate({ clipPath: [`circle(0 at ${x}px ${y}px)`, `circle(${end}px at ${x}px ${y}px)`] },
        { duration: 750, easing: 'cubic-bezier(.65,0,.35,1)', pseudoElement: '::view-transition-new(root)' });
    });
  }));
})();
