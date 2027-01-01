// The terminals: one engine for every Claude Code, Codex and zsh pane on the page.
// A session is a short script (see content.js). compile() turns it into a timeline, claude() and codex() say
// what is on screen at second t, paint() places it on the cell grid, and tui() plays it in an element.
//
// Script lines: `> prompt`, `^ prompt` (pasted at once), `>> ` (queued while it works), `$ command`,
// `read|search|write path`, `edit path` with an indented diff, `agent Name: task`, `plan [x] a | [>] b`,
// `ask command` (or `ask plan.md`, the plan approval), `planned` (the plan file was written), `think 2`, `wait 2`, `done`, `<< message` (from a peer or an annotation, mid-turn; `\n` breaks a line in this and in `^`), `here` (the page opens at this
// point and loops back to it; `age` and `tokens` count for what came before). Anything else is the agent talking. `[3s]` sets a duration.

//
// A zsh script is what the terminal shows: `$ command` is typed at the prompt, every other line is output, where
// `{g|text}` colors text (g, y, c, r, d for dim). `here` works as above.

import { ICONS } from './parts.js';

/* The CLIs' own colours. Claude Code: its dark and light themes. Codex: codex-rs/tui/src/style.rs. */
const DARK = { bg: '#151515', faint: '#4a4a4a', fg: '#eaeaea', dim: '#9e9e9e', clay: '#d77757', clayHi: '#f0a688', green: '#4eba65', red: '#ff6b80', code: '#b1b9f9', amber: '#ffb807', rule: '#7c7c7c', sent: '#373737',
  xdim: '#8a8a8a', xlow: '#6f6f6f', xsent: '#2a2a2a', xinput: '#262626', yellow: '#f4dcae', lime: '#a1d89e', pink: '#f4c6cc', warn: '#bb9c5b', blue: '#63a8f8', tip: '#f07d9d', plan: '#48968c', key: '#9ade96', addBg: '#16301d', delBg: '#3a1a1d' };
const LIGHT = { bg: '#fdfcf9', faint: '#c4c4c4', fg: '#000000', dim: '#666666', clay: '#d77757', clayHi: '#f59575', green: '#2c7a39', red: '#ab2b3f', code: '#5769f7', amber: '#966c1e', rule: '#999999', sent: '#efeeea',
  xdim: '#6f6f6f', xlow: '#8f8f8f', xsent: '#f1f0ec', xinput: '#f1f0ec', yellow: '#87631b', lime: '#3d7a3a', pink: '#a1476a', warn: '#87631b', blue: '#1c64c8', tip: '#b8336a', plan: '#006666', key: '#2c7a39', addBg: '#c7e1cb', delBg: '#fdd2d8' };

const CW = 8.5, RH = 18.5, PX = 16.5, PY = 5; // one cell, and the padding inside a pane's body
const C = { ...DARK };
const clamp = (v, a, b) => Math.min(b, Math.max(a, v));
const mix = (a, b, p) => '#' + [1, 3, 5].map((i) => Math.round(parseInt(a.slice(i, i + 2), 16) * (1 - p) + parseInt(b.slice(i, i + 2), 16) * p).toString(16).padStart(2, '0')).join('');

/* ---------- script -> timeline ---------- */
// `pace` shortens the agent's own work; typing and waiting keep their length. `beat` shortens the pauses between steps.
function compile(src, pace = 1, beat = 1) {
  const items = [], turns = [];
  let t = 0.4, turn = null, last = null, here;
  const take = (s, d, k = pace) => { const m = s.match(/\s*\[(\d+(?:\.\d+)?)s\]\s*$/); return m ? [s.slice(0, m.index), m[1] * k] : [s, d * k]; };
  const open = () => { if (!turn) { turn = { t0: t, t1: Infinity }; turns.push(turn); } };
  const close = () => { if (turn) { t += 0.7 * beat; turn.t1 = t; items.push({ k: 'end', t0: t, t1: t, turn }); turn = null; } };
  const push = (k, d, o) => { const it = { k, t0: t, t1: t + d, ...o }; items.push(it); t += d; return it; };
  for (const raw of String(src || '').replace(/\r/g, '').split('\n')) {
    if (/^\s{2,}\S/.test(raw) && last && (last.k === 'say' || last.k === 'edit')) {
      if (last.k === 'say') { last.lines.push(raw.trim()); const d = clamp(last.lines.join('').length / 170, 0.3, 4) * pace; t = last.t0 + d + 0.5 * beat; last.t1 = last.t0 + d; }
      else { const b = raw.slice(2); last.diff.push({ s: /^[+-]/.test(b) ? b[0] : ' ', x: /^[+-]/.test(b) ? b.slice(1).replace(/^ /, '') : b.replace(/^ {1,2}/, '') }); }
      continue;
    }
    const line = raw.trim(); if (!line || line[0] === '#') continue;
    let m; last = null;
    if (line === 'here') here = t;
    else if ((m = line.match(/^<<\s*(.*)$/))) { open(); items.push({ k: 'sent', t0: t, t1: t, x: m[1].replaceAll('\\n', '\n') }); t += 0.8; }
    else if ((m = line.match(/^(>>|>|\^)\s*(.*)$/))) {
      if (m[1] !== '>>') close();
      const [x, d] = take(m[2].replaceAll('\\n', '\n'), clamp(m[2].length / 38, 0.7, 2.8), 1);
      t += 0.35 * beat;
      push('type', (m[1] === '^' ? 1.2 : d + 0.5), { x, dur: d, recall: m[1] === '^' });
      items.push({ k: 'sent', t0: t, t1: t, x, first: !turn }); const fresh = !turn; open(); t += (fresh ? 1.2 : 0.8) * beat;
    } else if ((m = line.match(/^\$\s*(.*)$/))) { open(); const [x, d] = take(m[1], 1.3); push('tool', d, { v: 'shell', x }); t += 0.15 * beat; }
    else if ((m = line.match(/^(read|search|write)\s+(.*)$/i))) {
      open(); const [x, d] = take(m[2], 0.9); const n = x.match(/\s\+(\d+)$/);
      push('tool', d, { v: m[1].toLowerCase(), x: n ? x.slice(0, n.index) : x, add: n ? +n[1] : 0 }); t += 0.1;
    } else if ((m = line.match(/^edit\s+(.*)$/i))) { open(); const [x, d] = take(m[1], 1.1); last = push('edit', d, { x, diff: [] }); t += 0.35 * beat; }
    else if ((m = line.match(/^agent\s+([^:]+):\s*(.*)$/i))) {
      open(); const [x, d] = take(m[2], 5); const p = items[items.length - 1];
      const g = p && p.k === 'agent' ? p.g : { t0: t, t1: 0, n: 0 };
      const s = g.t0 + g.n * 0.45; g.n++; const it = { k: 'agent', name: m[1].trim(), x, t0: s, t1: s + d, d, g }; items.push(it);
      g.t1 = Math.max(g.t1, it.t1); t = g.t1 + 1.1;
    } else if ((m = line.match(/^plan\s+(.*)$/i))) { open(); push('plan', 0.8, { steps: m[1].split('|').map((s) => { const q = s.trim().match(/^\[(.)\]\s*(.*)$/); return q ? { s: q[1], x: q[2] } : { s: ' ', x: s.trim() }; }) }); }
    else if (line === 'planned') { open(); push('planned', 0.6, { x: line }); }
    else if ((m = line.match(/^ask\s+(.*)$/i))) { open(); const [x, d] = take(m[1], 2.6); push('ask', d, { x }); t += 0.3; }
    else if ((m = line.match(/^status\s+(.*)$/i))) { items.push({ k: 'status', t0: t, t1: t, x: m[1] }); }
    else if ((m = line.match(/^tip\s+(.*)$/i))) { items.push({ k: 'tip', t0: t, t1: t, x: m[1] }); }
    else if ((m = line.match(/^(wait|think)\s+(\d+(?:\.\d+)?)s?$/i))) { if (m[1].toLowerCase() === 'think') { open(); push('think', m[2] * pace, {}); } else t += +m[2]; }
    else if (/^done$/i.test(line)) close();
    else { open(); const x = line.replace(/^\*\s+/, ''); const d = clamp(x.length / 170, 0.3, 4) * pace; last = push('say', d, { lines: [x] }); t += 0.5 * beat; }
  }
  close();
  return { items, turns, end: t, here };
}

/* ---------- text helpers ---------- */
function rich(text, fg, code) {
  const out = []; let on = false;
  for (const ch of text) { if (ch === '`') { on = !on; continue; } out.push([ch, on ? code : fg]); }
  return out;
}
function wrap(chars, w, w2 = w) {
  const lines = []; let line = [], i = 0; const W = () => (lines.length ? w2 : w);
  while (i < chars.length) {
    let j = i; while (j < chars.length && chars[j][0] !== ' ') j++;
    let word = chars.slice(i, j);
    if (line.length && line.length + word.length > W()) { while (line.length && line[line.length - 1][0] === ' ') line.pop(); lines.push(line); line = []; }
    while (word.length > W()) { lines.push(word.slice(0, W())); word = word.slice(W()); }
    line = line.concat(word); i = j;
    while (i < chars.length && chars[i][0] === ' ') { line.push(chars[i]); i++; }
  }
  while (line.length && line[line.length - 1][0] === ' ') line.pop();
  lines.push(line); return lines;
}
// A sent or typed message, which keeps its own line breaks.
const message = (text, w) => text.split('\n').flatMap((p) => wrap(rich(p, C.fg, C.fg), w));
const segs = (chars, col) => { const o = []; chars.forEach(([ch, k], i) => { const p = o[o.length - 1]; if (p && p.k === k) p.t += ch; else o.push({ c: col + i, t: ch, k }); }); return o; };
const S = (c, t, k, o) => ({ c, t, k, ...o });
const run = (col, ...parts) => { const o = []; let c = col; for (const [t, k, x] of parts) { if (t) o.push({ c, t, k, ...x }); c += [...t].length; } o.end = c; return o; };
const clip = (list, max, k) => { const o = []; for (const s of list) { const n = [...s.t]; if (s.c + n.length <= max) o.push(s); else { if (s.c < max - 1) o.push({ ...s, t: n.slice(0, max - 1 - s.c).join('') }); o.push(S(Math.max(s.c, max - 1), '…', k)); break; } } return o; };
const cut = (list, max) => list.filter((s) => s.c < max).map((s) => ({ ...s, t: [...s.t].slice(0, max - s.c).join('') }));
const pl = (n, w) => n + ' ' + w + (n === 1 ? '' : 's');
const secs = (s) => { s = Math.floor(s); return s < 60 ? s + 's' : Math.floor(s / 60) + 'm ' + String(s % 60).padStart(2, '0') + 's'; };
const toks = (n) => (n < 1000 ? '' + Math.floor(n) : (n / 1000).toFixed(1) + 'k');
const diffRows = (diff, col, cols, codex) => {
  let n = 12; return diff.map((d) => {
    const no = d.s === '-' ? n : n++; const k = d.s === '+' ? (codex ? C.lime : C.fg) : d.s === '-' ? (codex ? C.red : C.fg) : C.dim;
    const r = cut([S(col, String(no).padStart(4) + ' ', codex ? C.xdim : C.dim), S(col + 5, d.s, d.s === '+' ? C.green : d.s === '-' ? C.red : C.dim), S(col + 7, d.x, k)], cols);
    if (d.s !== ' ') r.band = { x: col, w: cols - col, bg: d.s === '+' ? C.addBg : C.delBg }; return r;
  });
};
/* consecutive tool calls fold into one summary line */
function fold(items) {
  const out = []; let g = null;
  for (const it of items) {
    if (it.k === 'tool') { if (g) { g.list.push(it); g.t1 = it.t1; } else { g = { k: 'tools', t0: it.t0, t1: it.t1, list: [it] }; out.push(g); } }
    else if (it.k === 'agent') { const p = out[out.length - 1]; if (p && p.k === 'agents' && p.g === it.g) p.list.push(it); else out.push({ k: 'agents', t0: it.t0, t1: it.g.t1, g: it.g, list: [it] }); g = null; }
    else { if (it.k !== 'status' && it.k !== 'tip') g = null; out.push(it); }
  }
  return out;
}
const prefix = (t, item) => { const n = Math.floor(item.x.length * clamp((t - item.t0) / item.dur, 0, 1)); return item.recall ? item.x : item.x.slice(0, n); };
const shown = (tl, t) => { let typing = null, turn = null, title = false; for (const i of tl.items) { if (i.k === 'type' && t >= i.t0 && t < i.t1) typing = i; } for (const r of tl.turns) if (t >= r.t0 && t < r.t1) turn = r; return { typing, turn }; };

// Time and tokens spent before the page opened belong to the turn that was running then, not to a later one.
const before = (tl, turn, n) => (turn.t0 <= (tl.here ?? Infinity) ? n : 0);

/* ---------- Claude Code ---------- */
const GLYPH = ['·', '·', '·', '✢', '✳', '✶', '✻', '✽', '✽', '✽', '✻', '✶', '✳', '✢'];
function claude(tl, t, o) {
  const { cols, rows, clock } = o, W = cols - 2, now = fold(tl.items).filter((i) => i.t0 <= t), { typing, turn } = shown(tl, t);
  const blocks = [];
  if (o.banner) blocks.push([[], run(11, ['Claude Code', C.fg], [' v' + o.version, C.dim]), cut(run(11, [o.model + ' with ' + o.effort + ' effort · ' + o.plan, C.dim]), cols), run(11, [o.cwd, C.dim]), []]);
  let live = [], ranAgents = false, hook = '', ask = null, think = 0;
  for (const it of now) {
    if (it.k === 'sent') { blocks.push(message(it.x, W).map((l, i) => { const r = (i ? [] : [S(0, '❯', C.dim)]).concat(segs(l, 2)); r.band = { x: 0, w: cols, bg: C.sent }; return r; })); if (it.first && t < it.t0 + 0.8) hook = 'UserPromptSubmit hooks… ' + (1 + Math.floor((t - it.t0) / 0.27)) + '/3'; }
    else if (it.k === 'say') {
      let left = Math.floor(it.lines.join('').length * clamp((t - it.t0) / Math.max(0.01, it.t1 - it.t0), 0, 1)) + 1, b = [], first = true, prevList = false;
      for (const ln of it.lines) {
        if (left <= 0) break; const li = /^- /.test(ln), chars = rich(ln, C.fg, C.code).slice(0, left); left -= ln.length;
        if (b.length && (!li || !prevList)) b.push([]); prevList = li;
        const ls = li ? wrap(chars.slice(2), W - 2) : wrap(chars, W);
        ls.forEach((l, i) => { const r = segs(l, li ? 4 : 2); if (li && !i) r.unshift(S(2, '-', C.fg)); if (first) { r.unshift(S(0, '●', C.fg)); first = false; } b.push(r); });
      }
      blocks.push(b);
    } else if (it.k === 'tools') {
      const act = t < it.t1, seen = it.list.filter((x) => x.t0 <= t), cur = seen[seen.length - 1], parts = [];
      const cnt = (f) => seen.filter(f), add = (arr, a, b, noun) => { if (arr.length) parts.push([(act ? a : b) + ' ' + pl(arr.length, noun), arr.reduce((s, x) => s + (x.add || 0), 0)]); };
      const sp = (x) => /scratchpad/.test(x.x);
      add(cnt((x) => x.v === 'write' && sp(x)), 'making', 'made', 'scratchpad edit'); add(cnt((x) => x.v === 'write' && !sp(x)), 'writing', 'wrote', 'file');
      add(cnt((x) => x.v === 'search'), 'searching for', 'searched for', 'pattern'); add(cnt((x) => x.v === 'read'), 'reading', 'read', 'file'); add(cnt((x) => x.v === 'shell'), 'running', 'ran', 'shell command');
      const k = act ? C.fg : C.dim, r = []; parts.forEach(([x, n], i) => { r.push([(i ? ', ' : '') + (i ? x : x[0].toUpperCase() + x.slice(1)), k]); if (n) r.push([' +' + n, C.green]); }); if (act) r.push(['…', k]);
      const b = [clip(run(2, ...r), cols, k)];
      if (act) { b[0].unshift(S(0, '●', Math.floor(clock * 1.6) % 2 ? C.dim : C.faint)); b.push(clip([S(2, '⎿', C.dim), S(5, (cur.v === 'shell' ? '$ ' : cur.v === 'search' ? '"' : '') + cur.x + (cur.v === 'search' ? '"' : ''), C.dim)], cols, C.dim)); }
      else if (t < it.t1 + 0.45) hook = 'PostToolUse hooks… 1/2';
      blocks.push(b);
    } else if (it.k === 'agents') {
      ranAgents = true;
      for (const a of it.list) if (t >= a.t0) { const init = t < a.t0 + 0.9; blocks.push([clip([S(0, '●', init ? C.dim : C.green), S(2, a.name + '(' + a.x + ')', C.fg)], cols, C.fg), init ? [S(2, '⎿', C.dim), S(5, 'Initializing…', C.dim)] : clip([S(2, '⎿', C.dim), ...run(5, ['Backgrounded agent', C.fg], [' (↓ to manage · ctrl+o to expand)', C.dim])], cols, C.dim)]); if (t < a.t1) live.push(a); }
      const s = it.g.t0 + it.g.n * 0.45 + 0.9, end = it.g.t1;
      if (t > s) blocks.push([[S(0, '●', t < end ? C.dim : C.green), S(2, t < end ? 'Waiting for background work…' : 'Waited for background work', C.fg)]]);
      for (const a of it.list) { if (t > a.t1 && t > s) blocks.push([clip([S(0, '›', C.dim), S(2, 'Message from @' + a.name + ' (ctrl+o to expand)', C.dim)], cols, C.dim)]); }
      for (const a of it.list) { if (t > Math.max(a.t1, s) + 0.5) blocks.push([clip([S(0, '●', C.green), ...run(2, ['Agent "' + a.x + '" finished', C.fg], [' · ' + secs(a.d), C.dim])], cols, C.dim)]); }
    } else if (it.k === 'edit') {
      const act = t < it.t1, p = it.diff.filter((d) => d.s === '+').length, m = it.diff.filter((d) => d.s === '-').length;
      const b = [clip([S(0, '●', act ? C.dim : C.green), S(2, 'Update(' + it.x + ')', C.fg)], cols, C.fg)];
      if (act) b.push([S(2, '⎿', C.dim), S(5, 'Editing…', C.dim)]);
      else { b.push([S(2, '⎿', C.dim), S(5, [p && 'Added ' + pl(p, 'line'), m && (p ? 'removed ' : 'Removed ') + pl(m, 'line')].filter(Boolean).join(', ') || 'Updated', C.fg)]); b.push(...diffRows(it.diff, 5, cols)); }
      blocks.push(b);
    } else if (it.k === 'plan') {
      const b = [[S(0, '●', C.green), S(2, 'Update Todos', C.fg)]];
      it.steps.forEach((s, i) => { const d = /x/i.test(s.s), a = s.s === '>'; wrap(rich(s.x, d ? C.dim : C.fg, C.code), cols - 7).forEach((l, j) => { const r = segs(l, 7); if (d) r.forEach((q) => (q.d = 'line-through')); if (a) r.forEach((q) => (q.k = C.code)); if (!j) r.unshift(S(5, d ? '☒' : '☐', a ? C.code : d ? C.dim : C.fg)); if (!i && !j) r.unshift(S(2, '⎿', C.dim)); b.push(r); }); });
      blocks.push(b);
    } else if (it.k === 'planned') {
      blocks.push([[S(0, '●', C.green), S(2, 'Updated plan', C.fg)], [S(2, '⎿', C.dim), S(5, '/plan to preview', C.dim)]]);
    } else if (it.k === 'ask') { if (t < it.t1) ask = it; else if (!/\.md$/.test(it.x)) blocks.push([clip([S(0, '●', C.green), S(2, 'Bash(' + it.x + ')', C.fg)], cols, C.fg), [S(2, '⎿', C.dim), S(5, 'Allowed', C.dim)]]); }
    else if (it.k === 'think') think = Math.max(1, Math.round(it.t1 - it.t0));
    else if (it.k === 'end') blocks.push([[S(0, '✻', C.dim), S(2, o.pastWord + ' for ' + secs(before(tl, it.turn, o.age) + it.t0 - it.turn.t0) + ' · done ' + o.clockText, C.dim)]]);
  }
  const last = tl.items[tl.items.length - 1];
  const body = []; blocks.forEach((b, i) => { if (i) body.push([]); body.push(...b); });

  const foot = []; let focusRow = null, cur = null;
  if (turn && !ask) {
    const e = t - turn.t0, word = o.word + '…', n = [...word].length, pos = n + 6 - (Math.floor(clock / 0.2) % (n + 14));
    if (t > turn.t1 - 0.6) hook = 'Stop hooks… ' + (1 + Math.floor((t - turn.t1 + 0.6) / 0.21)) + '/3';
    const g = [S(0, GLYPH[Math.floor(clock / 0.12) % GLYPH.length], C.clay)];
    g.push(...segs([...word].map((ch, i) => [ch, Math.abs(i - pos) < 1 ? C.clayHi : Math.abs(i - pos) < 2 ? mix(C.clay, C.clayHi, 0.55) : C.clay]), 2));
    const inner = [hook && 'running ' + hook, secs(before(tl, turn, o.age) + e), e > 1.2 && '↓ ' + toks(before(tl, turn, o.tokens) + Math.floor(e * 7) * 9.4 + 8) + ' tokens', !hook && tl.items.some((i) => i.k === 'think' && t >= i.t0 && t < i.t1) ? 'thinking with ' + o.effort + ' effort' : !hook && think ? 'thought for ' + think + 's' : ''].filter(Boolean).join(' · ');
    foot.push([], clip([...g, S(n + 3, '(' + inner + ')', C.dim)], cols, C.dim));
  }
  foot.push([]);
  if (ask) {
    const a = t - ask.t0; const r = [S(0, '', C.rule)]; r.rule = [[0, cols, C.code]];
    if (/\.md$/.test(ask.x)) foot.push(r, [S(1, 'Ready to code?', C.code)], [], [S(1, "Here is Claude's plan:", C.fg)], ...o.preview.map((l) => cut([S(3, l, C.dim)], cols)), [], [S(1, 'Would you like to proceed?', C.fg)], [], [S(1, '❯', C.code), S(3, '1. Yes, and use auto mode', C.code)], [S(3, '2. Yes, manually approve edits', C.fg)], [S(3, '3. Tell Claude what to change', C.fg)], [], cut([S(1, 'ctrl+g to edit in canopy · ' + ask.x, C.dim)], cols));
    else foot.push(r, [S(1, 'Bash command', C.code)], [], cut([S(3, ask.x, C.fg)], cols), [], [S(1, 'Do you want to proceed?', C.fg)],
      [S(1, '❯', C.code), S(3, '1. Yes', a > (ask.t1 - ask.t0) - 0.5 ? C.green : C.code)], cut([S(3, "2. Yes, and don't ask again for this command", C.fg)], cols), [S(3, '3. No, and tell Claude what to do differently', C.fg)].map((s) => cut([s], cols)[0]), [], [S(1, 'Esc to cancel', C.dim)]);
  } else {
    const top = []; const h = typing && typing.recall ? 'History 99/100' : ''; if (h) { top.push(S(4, h, C.dim)); top.rule = [[0, 3, C.rule], [19, cols, C.rule]]; } else top.rule = [[0, cols, C.rule]]; foot.push(top);
    const tx = typing ? prefix(t, typing) : '', ls = message(tx, W);
    ls.forEach((l, i) => { const r = segs(l, 2); if (!i) r.unshift(S(0, '❯', o.focused ? C.fg : C.dim)); if (i === ls.length - 1) r.cur = { c: 2 + l.length + (/ $/.test(tx) ? 1 : 0) }; foot.push(r); });
    const bot = []; bot.rule = [[0, cols, C.rule]]; foot.push(bot, []);
    const sep = [' · ', C.dim], [mark, label, ink] = o.mode === 'plan' ? ['⏸', ' plan mode on', C.plan] : ['⏵⏵', ' auto mode on', C.amber];
    const f = [[mark, ink], [label, ink], [' (shift+tab to cycle)', C.dim]];
    if (o.pr) f.push(sep, ['PR ', C.dim], ['#' + o.pr, C.amber, { d: 'underline' }]);
    if (ranAgents && !live.length) f.push([' · /tasks to see subagents', C.dim]); if (turn) f.push([' · esc to interrupt', C.dim]);
    if (+o.agents && tl.turns.some((r) => t >= r.t0)) f.push([' · ← ' + o.agents + ' agents', C.dim]); if (live.length) f.push([' · ↓ to manage', C.dim]);
    foot.push(clip(run(2, ...f), cols - 1, C.dim));
    if (live.length) {
      foot.push([], [S(2, '•', C.fg), S(4, 'main', C.fg)]); const nw = Math.max(...live.map((a) => a.name.length));
      live.forEach((a) => { const e = t - a.t0, r = secs(e) + (e > 1.4 ? ' · ' + (e < 3.2 ? '↑ ' : '↓ ') + toks(9000 + Math.floor(e * 2) * 3900) + ' tokens' : ''); foot.push([S(2, '○', C.dim), S(4, a.name, C.dim), ...clip([S(6 + nw, a.x, C.dim)], cols - 4 - r.length, C.dim), S(cols - 2 - r.length, r, C.dim)]); });
    }
  }
  return { body, foot, rows };
}

/* ---------- Codex ---------- */
function codex(tl, t, o) {
  const { cols, rows, clock } = o, W = cols - 2, now = fold(tl.items).filter((i) => i.t0 <= t), { typing, turn } = shown(tl, t), D = C.xdim;
  const body = []; let bg = 0, hook = false, status = 'Working', st0 = -9, tip = '', title = '', ask = null, prev = '';
  const gap = () => { if (body.length) body.push([]); };
  if (o.update) {
    const r = []; r.box = { h: 8 }; body.push(r); const pad = cols - 4;
    const lines = [run(2, ['✨', C.fg], [' ', C.fg]).concat(run(5, ['Update available!', C.blue], [' ' + o.version + ' -> ' + o.nextVersion, C.fg]))];
    wrap([...rich('Run ', C.fg), ...rich("sh -c 's=$(curl -fsSL https://chatgpt.com/codex/install.sh) && CODEX_NON_INTERACTIVE=1 eval \"$s\"'", C.blue), ...rich(' to update.', C.fg)], pad).forEach((l) => lines.push(segs(l, 2)));
    lines.push([], [S(2, 'See full release notes:', C.fg)], cut([S(2, 'https://github.com/openai/codex/releases/latest', C.blue, { d: 'underline' })], cols - 2)); r.box.h = lines.length + 2; body.push(...lines, [], []);
  }
  if (o.banner) body.push([], [S(2, '>_', C.blue), S(5, 'OpenAI Codex', C.fg), S(18, '(v' + o.version + ')', D)], [S(5, o.cwd, D)]);
  const firstSent = tl.items.find((i) => i.k === 'sent');
  for (const it of now) {
    if (it.k === 'sent') {
      gap(); const f = { x: 0, w: cols, bg: C.xsent }; const pad = () => { const r = []; r.band = f; return r; }; body.push(pad());
      message(it.x, W - 2).forEach((l, i) => { const r = segs(l, i ? 4 : 2); if (!i) r.unshift(S(0, '›', C.dim)); r.band = f; body.push(r); }); body.push(pad()); prev = 'sent'; status = 'Working';
    } else if (it.k === 'say') {
      gap(); let left = Math.floor(it.lines.join('').length * clamp((t - it.t0) / Math.max(0.01, it.t1 - it.t0), 0, 1)) + 1, first = true, pli = false;
      for (const ln of it.lines) {
        if (left <= 0) break; const li = /^- /.test(ln), chars = rich(ln, C.fg, C.blue).slice(0, left); left -= ln.length; if (!first && (!li || !pli)) body.push([]); pli = li;
        (li ? wrap(chars.slice(2), W - 2) : wrap(chars, W)).forEach((l, i) => { const r = segs(l, li ? 4 : 2); if (li && !i) r.unshift(S(2, '-', C.fg)); if (first) { r.unshift(S(0, '•', D)); first = false; } body.push(r); });
      } prev = 'say';
    } else if (it.k === 'tools' || it.k === 'agents') {
      const act = t < it.t1, seen = it.list.filter((x) => x.t0 <= t), cur = seen[seen.length - 1], n = seen.length;
      const cmd = (x) => (it.k === 'agents' ? 'canopy spawn codex --name ' + x.name.toLowerCase().replace(/\W+/g, '-') + ' -- "' + x.x + '"' : x.v === 'shell' ? x.x : x.v === 'read' ? 'cat ' + x.x : x.v === 'search' ? 'rg "' + x.x + '"' : 'apply_patch ' + x.x);
      if (act) { if (prev !== 'say' || n === 1) gap(); body.push(cut([S(4, '▸', D), S(6, (n > 1 ? pl(n - 1, 'tool call') + ' · ' : '') + 'Running ' + cmd(cur), D)], cols)); if (t - cur.t0 > 0.6) bg = 1; }
      else { if (prev !== 'say') gap(); body.push(cut([S(4, '▸', D), S(6, n > 1 ? 'Ran ' + pl(n, 'command') : 'Ran ' + cmd(cur), D)], cols)); if (t < it.t1 + 0.4) hook = true; } prev = 'tools';
    } else if (it.k === 'edit') {
      const p = it.diff.filter((d) => d.s === '+').length, m = it.diff.filter((d) => d.s === '-').length; if (t < it.t1) { hook = false; continue; }
      gap(); body.push(cut([S(0, '•', D), ...run(2, ['Edited ', C.fg], [it.x + ' (', C.fg], ['+' + p, C.green], [' ', C.fg], ['-' + m, C.red], [')', C.fg])], cols), ...diffRows(it.diff, 4, cols, true)); prev = 'edit';
    } else if (it.k === 'plan') {
      gap(); body.push([S(0, '•', D), S(2, 'Updated Plan', C.fg)]);
      it.steps.forEach((s, i) => { const d = /x/i.test(s.s), a = s.s === '>'; wrap(rich(s.x, d ? D : a ? C.blue : C.fg, C.blue), cols - 6).forEach((l, j) => { const r = segs(l, 6); if (d) r.forEach((q) => (q.d = 'line-through')); if (!j) r.unshift(S(4, d ? '✔' : '□', d ? D : a ? C.blue : C.fg)); if (!i && !j) r.unshift(S(2, '└', D)); body.push(r); }); }); prev = 'plan';
    } else if (it.k === 'ask') { if (t < it.t1) ask = it; else { gap(); body.push(cut([S(0, '✔', C.green), ...run(2, ['You approved codex to run ', C.fg], [it.x, D], [' this time', C.fg])], cols)); prev = 'ask'; } }
    else if (it.k === 'status') { status = it.x; st0 = it.t0; } else if (it.k === 'tip') tip = it.x;
  }
  if (firstSent && t > firstSent.t0 + 1.4) title = t > firstSent.t0 + 4.5 && o.thread ? o.thread : firstSent.x.length > 60 ? firstSent.x.slice(0, 60).trim() + '…' : firstSent.x;
  const foot = [];
  if (turn && !ask) {
    const e = t - turn.t0, chars = [...status], pos = ((clock % 2.6) / 0.9) * (chars.length + 4) - 2, rev = (t - st0) * 28, p = clock % 2.2, dim = p > 1.5 ? Math.sin(((p - 1.5) / 0.7) * Math.PI) : 0;
    foot.push([], cut([S(0, '•', mix(C.fg, C.faint, dim)), ...segs(chars.map((ch, i) => [ch, i > rev ? C.bg : mix(C.xlow, C.fg, Math.max(clamp(1 - Math.abs(i - pos) / 2.4, 0, 1), rev < chars.length + 3 ? clamp(1 - (rev - i) / 3, 0, 1) : 0))]), 2),
      ...run(chars.length + 3, ['(' + secs(before(tl, turn, o.age) + e) + ' • ', D], ['esc', C.fg], [' to interrupt)', D], [hook ? ' · Running hooks' : bg ? ' · 1 background terminal running · /ps to view · /stop to close' : '', D])], cols));
    if (tip) foot.push([S(2, '└', D), S(4, 'Tip:', C.tip), ...segs(rich(tip, D, C.key), 9)]);
  }
  foot.push([]);
  if (ask) {
    const ok = t > ask.t1 - 0.5; foot.push([S(2, 'Would you like to run the following command?', C.fg)].map((s) => cut([s], cols)[0]), [], cut([S(2, '$', D), S(4, ask.x, C.fg)], cols), [], [S(0, '›', C.blue), S(2, '1. Yes, proceed (y)', ok ? C.key : C.blue)], cut([S(2, "2. Yes, and don't ask again for this command (p)", C.fg)], cols), ...wrap(rich('3. No, and tell Codex what to do differently (esc)', C.fg), cols - 2, cols - 5).map((l, i) => segs(l, i ? 5 : 2)), [], cut([S(2, 'Press enter to confirm or esc to cancel', D)], cols));
  } else {
    const f = { x: 0, w: cols, bg: C.xinput }, pad = () => { const r = []; r.band = f; return r; }, tx = typing ? prefix(t, typing) : ''; foot.push(pad());
    if (!tx) { const r = [S(0, '›', C.fg), S(2, 'Ask Codex to do anything', C.xdim)]; r.band = f; r.cur = { c: 2, ch: 'A' }; foot.push(r); }
    else { const ls = message(tx, W - 2); ls.forEach((l, i) => { const r = segs(l, i ? 4 : 2); if (!i) r.unshift(S(0, '›', C.fg)); r.band = f; if (i === ls.length - 1) r.cur = { c: (i ? 4 : 2) + l.length + (/ $/.test(tx) ? 1 : 0) }; foot.push(r); }); }
    foot.push(pad());
    wrap([...rich(o.model + ' ' + o.effort, C.yellow), ...rich(' · ', D), ...rich(o.cwd, C.lime), ...(o.tokens ? rich(' · ' + Math.round(o.tokens / 1000) + 'K used', D) : []), ...(title ? [...rich(' · ', D), ...rich(title, C.pink)] : [])], W).forEach((l) => foot.push(segs(l, 2)));
    if (tx) foot.push(run(2, ['tab', C.fg], [' to queue message', D]));
    else { const r = run(2, ['←', C.fg], [' for agents · ', D], ['?', C.fg], [' for shortcuts', D]); if (+o.warnings && firstSent && t > firstSent.t0 + 0.6) { const w = o.warnings + ' warnings', c = cols - 1 - (2 + w.length + 14); if (c > r.end + 2) r.push(...run(c, ['⚠', D], [' ' + w, C.warn], [' · ', D], ['f2', C.fg], [' to view', D])); } foot.push(r); }
  }
  return { body, foot, rows };
}

/* ---------- zsh ---------- */
function compileShell(src) {
  const items = []; let t = 0, here;
  for (const line of src.split('\n')) {
    if (line === 'here') here = t;
    else if (line.startsWith('$ ')) { const t0 = t + 2.4, t1 = t0 + (line.length - 2) * 0.09; t = t1 + 0.5; items.push({ k: 'type', t0, t1, till: t, x: line.slice(2) }); }
    else items.push({ k: 'out', t0: t, t1: t, x: line });
  }
  return { items, turns: [], end: t, here };
}
// As macOS draws zsh with no setup: `user@host folder % `, and lines that break wherever the pane ends.
function zsh(tl, t, { cols, rows, cwd }) {
  const body = [], inks = { g: C.green, y: C.amber, c: '#2a93a8', r: C.red, d: C.dim }, prompt = `sam@MacBook-Air ${cwd.split('/').pop()} % `;
  const put = (chars) => { for (let i = 0; i === 0 || i < chars.length; i += cols) body.push(segs(chars.slice(i, i + cols), 0)); };
  const at = (typed) => { const n = (prompt + typed).length; put(rich(prompt + typed + ' ', C.fg)); body.at(-1).cur = { c: n % cols }; };
  for (const i of tl.items) {
    if (i.k === 'out') put([...i.x.matchAll(/\{(\w)\|([^}]*)\}|./g)].flatMap(([all, ink, x]) => rich(x ?? all, inks[ink] ?? C.fg)));
    else if (t < i.till) { at(i.x.slice(0, Math.max(0, Math.floor((t - i.t0) / 0.09)))); return { body, foot: [], rows }; }
    else put(rich(prompt + i.x, C.fg));
  }
  at('');
  return { body, foot: [], rows };
}

/* ---------- cells -> positioned boxes ---------- */
function paint(f, o) {
  const { rows, cols } = o, avail = Math.max(0, rows - f.foot.length), text = [], rects = [];
  const body = f.body.length > avail ? f.body.slice(f.body.length - avail) : f.body, cutTop = f.body.length - body.length;
  const px = (n) => Math.round(n * 100) / 100 + 'px';
  const put = (r, y) => {
    if (r.band) rects.push({ x: px(PX + r.band.x * CW), y: px(PY + y * RH), w: px(r.band.w * CW), h: px(RH + 0.3), bg: r.band.bg, bd: 'none', r: '0px' });
    for (const [a, b, k] of r.rule || []) rects.push({ x: px(PX + a * CW), y: px(PY + y * RH + 8.5), w: px((b - a) * CW), h: '1px', bg: k, bd: 'none', r: '0px' });
    if (r.box) rects.push({ x: px(PX + CW / 2), y: px(PY + y * RH + 8.5), w: px((cols - 1) * CW), h: px((r.box.h - 1) * RH + 1), bg: 'transparent', bd: '1px solid ' + C.xdim, r: '3px' });
    const sh = (x, yy, w, h, bg, cp, bd, rad) => rects.push({ x: px(x), y: px(PY + y * RH + yy), w: px(w), h: px(h), bg, bd: bd || 'none', r: rad || '0px', cp: cp || 'none' });
    for (const s of r) {
      const x0 = PX + s.c * CW;
      if (s.t === '●') { sh(x0 + 1.4, 6.4, 5.8, 5.8, s.k, 0, 0, '50%'); continue; }
      if (s.t === '⎿') { sh(x0 + 4, 14.5, 4.5, 0.75, s.k); sh(x0 + 4, 6.5, 0.75, 8.5, s.k); continue; }
      if (s.t === '❯') { sh(x0 + 1.6, 4, 5, 11, s.k, 'polygon(0 0,45% 0,100% 50%,45% 100%,0 100%,50% 50%)'); continue; }
      if (s.t === '⏸') { for (const d of [1, 5]) sh(x0 + d, 5, 2.2, 9, s.k); continue; }
      if (s.t === '⏵⏵') { for (const d of [0.6, 9]) sh(x0 + d, 5.7, 6.8, 7, s.k, 'polygon(0 0,100% 50%,0 100%)'); continue; }
      if (s.t && s.c < cols) text.push({ x: px(PX + s.c * CW), y: px(PY + y * RH), t: [...s.t].slice(0, cols - s.c).join(''), k: s.k, d: s.d || 'none' });
    }
    if (r.cur) { const c = r.cur; rects.push({ x: px(PX + c.c * CW), y: px(PY + y * RH), w: px(CW), h: px(RH), bg: o.focused ? C.fg : 'transparent', bd: o.focused ? 'none' : '1px solid ' + C.fg, r: '0px' }); if (c.ch && o.focused) text.push({ x: px(PX + c.c * CW), y: px(PY + y * RH), t: c.ch, k: C.bg, d: 'none' }); }
  };
  body.forEach((r, i) => put(r, i)); f.foot.forEach((r, i) => put(r, rows - f.foot.length + i));
  rects.forEach((q) => { q.cp = q.cp || 'none'; });
  return { text, rects, cutTop };
}

/* ---------- playing it ---------- */
const DEFAULTS = {
  claude: { version: '2.1.358', model: 'Opus 5.6', plan: 'Claude Pro', word: 'Grooving', pastWord: 'Cogitated', clockText: '7:04 PM', agents: 0, pr: '' },
  codex: { version: '0.177.3', model: 'GPT-6.3 Astra', thread: '', warnings: 0, update: false },
  zsh: {},
};
const esc = (s) => s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');
export const calm = matchMedia('(prefers-reduced-motion: reduce)').matches;
const VIEWS = { claude, codex, zsh };
export const tuiSize = (cols, rows) => ({ w: Math.round(cols * CW + 34), h: Math.round(rows * RH + 50) });

const playing = new Set();
const seen = new IntersectionObserver((list) => { for (const { target, isIntersecting } of list) target.tui.show(isIntersecting); });
export function setTuiTheme(dark) {
  Object.assign(C, dark ? DARK : LIGHT);
  for (const el of document.querySelectorAll('.tui')) el.tui?.draw();
}
const FRAME = 1000 / 15;
let last = 0;
function tick(now) {
  if (!playing.size) return;
  requestAnimationFrame(tick);
  if (now - last < FRAME) return;
  const dt = Math.min(0.2, (now - last) / 1000);
  last = now;
  for (const t of playing) t.step(dt);
}

// Plays `script` in `el`, on as many cells as fit it. Only sessions on screen run. `onFrame(t, len)` follows its clock, so a scene
// (a quote flying in) stays in step with what the agent types. `onState` hears 'work', 'need', 'done' and '' (nothing asked yet).
export function tui(el, { kind = 'claude', script, cols = Math.floor((el.clientWidth - 32) / CW), rows = Math.floor((el.clientHeight - 8) / RH), cwd = '~/wren', banner = true, mode = 'auto', focused = false, hold = 6, loop = true, pace = 1, beat = 1, age = 0, tokens = 0, preview = [], driven = false, onFrame, onState }) {
  const o = { ...DEFAULTS[kind], mode, effort: 'medium', cols, rows, cwd, banner, focused, age, tokens, preview };
  const tl = kind === 'zsh' ? compileShell(script) : compile(script, pace, beat), len = tl.end + hold, view = VIEWS[kind];
  const from = tl.here ?? 0; // a session that opens mid-task stays mid-task
  let t = calm && !driven ? tl.end + 1 : from, clock = t, html = '', state;
  // The logo stays put: an icon redrawn with every frame would never finish loading.
  el.innerHTML = `<div class="cells"></div><svg class="clawd" style="top:${PY + RH}px"><use href="${ICONS}#i-clawd"/></svg>`;
  const [cells, logo] = el.children;
  const self = {
    len, end: tl.end, here: from,
    // When the first line matching `re` starts, or ends, once the page is open: a scene hangs its own steps on it.
    when: (re, end) => { const i = tl.items.find((q) => q.t0 >= from && q.k !== 'type' && re.test(q.x || q.lines?.join(' ') || '')); return end ? i.t1 : i.t0; },
    draw() {
      // The cursor is solid while something is being entered: just before, during, and as it is sent, by the user or a peer.
      const at = { ...o, clock, focused: focused || tl.items.some((i) => (i.k === 'type' || i.k === 'sent') && t >= i.t0 - 1.2 && t < i.t1 + 1.5) };
      const v = paint(view(tl, t, at), at);
      logo.style.visibility = kind === 'claude' && banner && v.cutTop < 1 ? '' : 'hidden';
      const next = v.rects.map((q) => `<i style="left:${q.x};top:${q.y};width:${q.w};height:${q.h};background:${q.bg}${q.bd === 'none' ? '' : `;border:${q.bd}`}${q.r === '0px' ? '' : `;border-radius:${q.r}`}${q.cp === 'none' ? '' : `;clip-path:${q.cp}`}"></i>`).join('')
        + v.text.map((s) => `<span style="left:${s.x};top:${s.y};color:${s.k}${s.d === 'none' ? '' : `;text-decoration:${s.d}`}">${esc(s.t)}</span>`).join('');
      if (next !== html) cells.innerHTML = html = next;
      const ask = tl.items.some((i) => i.k === 'ask' && t >= i.t0 && t < i.t1);
      const now = ask ? 'need' : tl.turns.some((r) => t >= r.t0 && t < r.t1) ? 'work' : t >= tl.end ? 'done' : '';
      if (now !== state) onState?.(state = now);
      onFrame?.(t, len);
    },
    step(dt) { clock += dt; t += dt; if (t > len) t = loop ? from : len; self.draw(); },
    seek(to) { t = to; self.draw(); },
    // Back to where the page opened, unless a scene drives this clock.
    restart() { if (!calm && !driven) self.seek(from); },
    resize(c, r) { if (c === o.cols && r === o.rows) return; o.cols = c; o.rows = r; self.draw(); },
    show(on) { if (calm) return; if (on && !playing.has(self)) { playing.add(self); if (playing.size === 1) requestAnimationFrame(tick); } else if (!on) playing.delete(self); },
  };
  el.classList.add('tui');
  el.tui = self;
  self.draw();
  if (!driven) seen.observe(el); // a driven session only moves by seek()
  return self;
}
