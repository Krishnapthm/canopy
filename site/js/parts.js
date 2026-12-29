// The app's parts, each a function that returns HTML. Sizes, colours and names follow the islands design;
// their styles are in app.css. Every section of the page is built from these.
import { DIFF, FILES, NOTE, PLAN, REMARKS, TREE } from './content.js';

export const esc = (s) => String(s).replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');
// A full address, so the parts also draw on the docs pages, which live in other folders.
export const ICONS = new URL('../icons.svg', import.meta.url).href;
export const icon = (id, cls = '') => `<svg class="i ${cls}" aria-hidden="true"><use href="${ICONS}#${id}"/></svg>`;
const ib = (id, label, cls = '') => `<span class="ib ${cls}" title="${label}">${icon(id)}</span>`;

/* ---------- code ---------- */
const TOKEN = /(\/\*\*.*?\*\/|\/\/.*$|^\s*#.*$)|("[^"]*"|'[^']*'|`[^`]*`|\b\d[\d._]*m?\b)|\b(import|export|from|type|const|let|function|return|async|await|default|for|of|if|new|true|false)\b|\b([A-Z]\w+)\b/g;
export const code = (line) => {
  let out = '', at = 0;
  for (const m of line.matchAll(TOKEN)) {
    out += esc(line.slice(at, m.index)) + `<b class="${m[1] ? 'c' : m[2] ? 's' : m[3] ? 'k' : 'y'}">${esc(m[0])}</b>`;
    at = m.index + m[0].length;
  }
  return out + esc(line.slice(at)) || ' ';
};
export const file = (name) => `<div class="code">${FILES[name].split('\n').map((l, i) => `<div class="ln"><span class="nn">${i + 1}</span><span>${code(l)}</span></div>`).join('')}</div>`;

/* ---------- panes ---------- */
const AGENT = { claude: ['i-claude', 'Claude Code'], codex: ['i-codex', 'Codex'] };
export const nameOf = ({ agent, title }) => (agent ? AGENT[agent][1] : title);
// A pane named inside a sentence, as the orchestrator writes it.
export const mention = (n, agent, name) => `<span class="at"><em>${n}</em>${icon(AGENT[agent][0], 'mark')}${esc(name)}</span>`;
const PORTS = ['n', 'e', 's', 'w'].map((s) => `<i class="port ${s}">${icon('i-plus')}</i>`).join('');
// st: 'work' (spinner), 'need' (amber), 'done' (green) or '' (idle). Bodies fill the rest of the pane.
export function pane({ id, n, agent, icon: ic, title, sub = '', st = '', w, h, body = '', acts = '', cls = '' }) {
  const i = agent ? AGENT[agent][0] : ic, name = nameOf({ agent, title });
  return `<section class="pane ${cls}" data-id="${id}" style="width:${w}px;height:${h}px" aria-label="${esc(name)} pane">
    <header><span class="no">${n}</span>${icon(i, agent ? 'mark' : '')}<span class="ttl">${esc(name)}</span><span class="sub">${esc(sub)}</span><span class="grow"></span>${acts}<span class="st ${st}"></span></header>
    <div class="body">${body}</div>${PORTS}</section>`;
}
export const agentBody = (session) => `<div data-tui="${session}"></div>`;
export const logBody = (name) => `<div class="log" data-log="${name}"></div>`;
export const logLine = (s) => `<div>${esc(s).replace(/\{(\w)\|([^}]*)\}/g, '<b class="$1">$2</b>') || ' '}</div>`;
// A shell as macOS zsh draws it with no setup: `user@host folder % `, plain text and a block cursor. `lines` are
// finished rows in logLine's markup; `typed` is what stands at the last prompt.
export const PROMPT = 'sam@MacBook-Air wren % ';
export const shell = (lines = [], typed = '') => lines.map(logLine).join('') + `<div>${esc(PROMPT + typed)}<i class="block"></i></div>`;
export const shellBody = (lines, typed) => `<div class="log shell">${shell(lines, typed)}</div>`;
// The buttons in the header of a selected pane: its color, Fit pane and Close.
export const paneActs = `<span class="ib" title="Color"><i class="swatch"></i></span>${ib('i-fit', 'Fit pane')}${ib('i-x', 'Close')}`;
export const noteBody = `<div class="note">${esc(NOTE)}</div>`;
export const webActs = ['i-left', 'i-right', 'i-reload'].map((i) => ib(i, '')).join('');

/* The floating helper bar under a pane, and the one that shows while you annotate. */
export const helper = (ids, on) => `<div class="tb helper">${ids.map((i) => (i === '|' ? '<hr>' : ib(i, '', i === on ? 'on' : ''))).join('')}</div>`;
export const annotate = (agent) => `<div class="tb helper note-bar">${ib('i-pen', 'Pen')}${ib('i-box', 'Box', 'on')}<span class="ib t">T</span><hr><span class="lbl">${icon(AGENT[agent][0], 'mark')}${AGENT[agent][1]}</span><span class="btn solid" data-send>Send</span></div>`;
// A mouse pointer as macOS draws it: an arrow, the I-beam over text (class `beam`), the hand over a button (class `link`).
export const pointer = '<svg class="ptr" viewBox="0 0 24 24" aria-hidden="true"><path class="arrow" d="M5 3v16l4.200-4 2.600 6 2.700-1.200-2.600-5.800H18z"/><path class="ibeam" d="M8 3.500c2.200 0 4 .7 4 2.400v12.200c0 1.700-1.800 2.400-4 2.400M16 3.500c-2.200 0-4 .7-4 2.400v12.200c0 1.700 1.800 2.400 4 2.400"/><g class="point"><path d="M6 14V4a2 2 0 0 1 4 0v5a2 2 0 0 1 4 0v1a2 2 0 0 1 4 0v1a2 2 0 1 1 4 0v3a8 8 0 0 1-8 8h-2c-2.800 0-4.500-.86-5.990-2.340l-3.600-3.600a2 2 0 0 1 2.830-2.820z"/><path class="line" d="M10 9v2M14 10v1.500M18 11v1.500"/></g><path class="ibeam in" d="M8 3.500c2.200 0 4 .7 4 2.400v12.200c0 1.700-1.800 2.400-4 2.400M16 3.500c-2.200 0-4 .7-4 2.400v12.200c0 1.700 1.800 2.400 4 2.400"/></svg>';
// The hand that drags a pane, open and then closed (class `shut`).
const HANDS = { open: ['M6 14V6a2 2 0 0 1 4 0V4a2 2 0 0 1 4 0v2a2 2 0 0 1 4 0v2a2 2 0 1 1 4 0v6a8 8 0 0 1-8 8h-2c-2.800 0-4.500-.86-5.990-2.340l-3.600-3.600a2 2 0 0 1 2.830-2.820z', 'M10 6v5M14 6v4.500M18 8v3'], fist: ['M6 14V9a2 2 0 0 1 4 0V8a2 2 0 0 1 4 0v1a2 2 0 0 1 4 0v2a2 2 0 1 1 4 0v3a8 8 0 0 1-8 8h-4a8 8 0 0 1-8-8a2 2 0 1 1 4 0z', 'M10 9v1.500M14 9v1.500M18 11v1'] };
export const hand = `<svg class="grabber" viewBox="0 0 24 24" aria-hidden="true">${Object.entries(HANDS).map(([k, [out, inner]]) => `<g class="${k}"><path d="${out}"/><path class="in" d="${inner}"/></g>`).join('')}</svg>`;
// Keeps the last four words of an element on one line, so no paragraph ends on a stray word.
export const glue = (el) => {
  const texts = [], walk = document.createTreeWalker(el, NodeFilter.SHOW_TEXT);
  while (walk.nextNode()) texts.push(walk.currentNode);
  let left = 3;
  for (const t of texts.reverse()) for (; left && t.data.includes(' '); left--) { const i = t.data.lastIndexOf(' '); t.data = `${t.data.slice(0, i)}\u00a0${t.data.slice(i + 1)}`; }
};
export const comment = (text, to, extra = '') => `<div class="card cm" ${extra}><p>${esc(text)}<i class="caret"></i></p><div class="cf"><span class="grow"></span><span class="btn solid" data-send>${icon(AGENT[to][0], 'mark')}Send</span></div></div>`;

/* ---------- the window ---------- */
export const lights = '<div class="isle lights"><b></b><b></b><b></b></div>';
// The pane list: a number and a state mark for each pane, and the current one (`on`, 1-based) opened out to its name.
export const chips = (list, names, on) => `<div class="isle chips">${list.map((c, i) => `<span class="chip ${c}${on === i + 1 ? ' on' : ''}" data-chip="${i + 1}"><em>${i + 1}</em><b>${esc(names[i] || '')}</b><i></i></span>`).join('')}</div>`;
export const toolbar = `<div class="isle tb tools">${ib('i-cursor', 'Select', 'on')}${ib('i-hand', 'Pan')}<hr>${ib('i-term', 'Terminal')}${ib('i-bot', 'Agent')}${ib('i-globe', 'Browser')}${ib('i-phone', 'Simulator')}${ib('i-note', 'Note')}<hr>${ib('i-link', 'Connect')}${ib('i-grid', 'Grid', 'gridkey')}</div>`;

const SPACES = [['We', 'wren', 1], ['Ca', 'canopy'], ['Re', 'resume'], ['Bl', 'blog'], ['Ho', 'homelab'], ['No', 'notes']];
export const strip = `<nav class="strip" aria-hidden="true">${SPACES.map(([m, name, on]) => `<span class="space ${on ? 'on' : ''}"><b>${m}</b>${name}</span>`).join('')}<span class="space"><b class="ghost">${icon('i-plus')}</b>New</span></nav>`;
export const tree = (shut = new Set(), at) => {
  let hide = 99;
  return TREE.map(([d, name, k, open], i) => {
    if (d > hide) return '';
    const on = open && !shut.has(i);
    hide = k === 'd' && !on ? d : 99;
    const live = open || FILES[name];
    return `<${live ? 'button' : 'span'} class="row ${name === at ? 'on' : ''}" style="padding-left:${7 + d * 11}px" ${open ? `data-fold="${i}" aria-expanded="${!!on}"` : FILES[name] ? `data-file="${name}"` : ''}>${k === 'd' ? icon('i-right', on ? 'chev open' : 'chev') : '<i class="chev"></i>'}${icon(k === 'd' ? (on ? 'i-folderopen' : 'i-folder') : `f-${k}`)}<span>${name}</span></${live ? 'button' : 'span'}>`;
  }).join('');
};
export const side = `<aside class="isle side">${strip}<div class="files"><div class="seg"><span class="on">Files</span><span>Changes</span></div><div class="rows">${tree()}</div><div class="ft">${icon('i-branch')}<span class="grow">release/2.4</span><b class="add">+96</b><b class="del">-41</b></div></div></aside>`;
export const tabs = (list, on, inner) => { const html = `<div class="tablist">${list.map(([id, ic, name]) => `<button class="tab ${id === on ? 'on' : ''}" data-tab="${id}">${icon(ic)}<span>${name}</span>${id === 'canvas' ? '' : `<i data-close="${id}" title="Close">${icon('i-x')}</i>`}</button>`).join('')}</div>${ib('i-plus', 'New tab')}<button class="ib" data-all aria-label="All tabs" title="All tabs">${icon('i-down')}</button>`; return inner ? html : `<div class="isle tabs">${html}</div>`; };

export const did = (text) => `<div class="did">${icon('i-check')}<span>${text}</span><u>Undo</u></div>`;
export const chat = (inner, on = 11) => `<aside class="isle orch"><div class="hd"><b>wren</b><span class="t3">follows space</span>${icon('i-down', 't3')}<span class="grow"></span>${ib('i-newchat', 'New chat')}${ib('i-x', 'Close')}</div>
  <div class="talk">${inner}</div>
  <div class="composer"><p class="ph"><span data-type></span><i class="caret"></i><em>Ask the orchestrator</em></p><div class="cf">${ib('i-plus', 'Attach')}<span class="t3 ctx">${icon('i-eye')}<span>${on} on canvas</span></span><span class="grow"></span>${ib('i-mic', 'Dictate')}<span class="send">${icon('i-up')}</span></div></div>
  <div class="ft"><span>Opus 5.6 <span class="t3">Medium</span></span><span class="grow"></span><span class="t3">31% context</span></div></aside>`;

/* ---------- iPhone 17 Pro: 402 x 874 points inside a titanium band ---------- */
export const iphone = (screen, island = '') => `<div class="iphone"><i class="key a"></i><i class="key b"></i><i class="key c"></i><i class="key d"></i><div class="screen">
  <div class="status"><b>9:41</b><span class="island">${island}</span><svg viewBox="0 0 78 14" aria-hidden="true"><path d="M1 9.500h2.600v3H1zM5.500 7.400h2.600v5.100H5.500zM10 4.700h2.600v7.800H10zM14.500 1.800h2.600v10.700h-2.600z"/><path d="M31 3.200c2.400 0 4.600 1 6.200 2.500l1.200-1.300A10.600 10.600 0 0 0 31 1.500c-2.900 0-5.500 1.100-7.400 2.900l1.200 1.300A8.900 8.900 0 0 1 31 3.200zm0 3.900c1.300 0 2.500.5 3.400 1.300l1.200-1.300a6.800 6.800 0 0 0-9.200 0l1.200 1.300c.9-.8 2.100-1.300 3.400-1.300zm0 3.500c-.7 0-1.300.3-1.700.7l1.700 1.900 1.700-1.900c-.4-.4-1-.7-1.700-.7z"/><rect x="47" y="1.500" width="24" height="11.400" rx="3.600" fill="none" stroke="currentColor" opacity=".45"/><rect x="49" y="3.500" width="20" height="7.400" rx="2"/><path d="M72.500 5.300v3.800c.8-.3 1.300-1.100 1.300-1.900s-.5-1.600-1.300-1.900z" opacity=".5"/></svg></div>
  ${screen}<i class="home"></i></div></div>`;

// Streets, a river, a park and three routes, shared by the driver app and the dispatch page.
const ROUTES = ['M60 330 L60 250 L150 250 L150 150 L260 150 L260 90', 'M420 340 L420 270 L330 270 L330 190 L470 190 L470 110', 'M560 60 L560 150 L640 150 L640 260 L540 260 L540 330'];
export const map = `<svg class="map" viewBox="0 0 700 380" preserveAspectRatio="xMidYMid slice" aria-hidden="true">
  <path class="river" d="M-20 300 C120 380 220 300 300 330 S520 420 720 300"/><rect class="park" x="170" y="170" width="140" height="80" rx="8"/><rect class="park" x="490" y="20" width="50" height="110" rx="8"/>
  <path class="street" d="M0 90H700M0 150H700M0 190H700M0 250H700M0 270H700M60 0V380M150 0V380M260 0V380M330 0V380M420 0V380M470 0V380M560 0V380M640 0V380M-20 60 720 210"/>
  ${ROUTES.map((d, i) => `<path class="route r${i}" d="${d}"/><circle class="stop" cx="${d.split(' ').at(-2).slice(1)}" cy="${d.split(' ').at(-1)}" r="6"/><g class="van" style="offset-path:path('${d}');animation-duration:${26 + i * 7}s"><circle r="10"/><circle r="4.500"/></g>`).join('')}</svg>`;

export const driver = (mark = '') => iphone(`<div class="drive"><div class="dmap">${map}<span class="turn">${icon('i-up')}<b>200 m</b>Mill Lane</span></div>
  <div class="sheet"><i class="grab"></i><small>Stop 4 of 9</small><h4>18 Mill Lane</h4><p>Oat &amp; Barley, 2 boxes</p><div class="dnote">${icon('i-note')}<span data-note>Ring twice. Leave with the bakery if nobody answers.</span></div><div class="who"><b>IK</b><span>Ines K.<small>Expected 18:20</small></span><span class="ib">${icon('i-chat')}</span></div>
  <div class="slide"><span class="knob">${icon('i-right')}</span><span class="old">Delivered</span><span class="new">Slide when delivered</span></div></div></div>${mark}<i class="tap"></i>`,
  `<em>${icon('i-bolt')}</em><em>4 min</em>`);

const STOPS = [['8412', '18 Mill Lane', 'Marta', '18:20', 'on time', 1], ['8413', '4 Quay Street', 'Jonas', '18:24', 'on time'], ['8409', '77 Alder Row', 'Priya', '18:02', 'delivered'], ['8416', '9 Station Road', 'Jonas', '18:41', 'on time'], ['8417', '31 Harbour View', 'Marta', '18:52', 'on time']];
const spark = (pts) => `<svg viewBox="0 0 80 24" aria-hidden="true"><path d="M${pts.map((y, i) => `${i * 80 / (pts.length - 1)} ${24 - y}`).join('L')}"/></svg>`;
export const dispatch = `<div class="web-app"><nav><b class="logo">${icon('i-bolt')}<b>wren</b></b>${[['i-canvas', 'Dispatch', 1], ['i-box', 'Orders', 0, 38], ['i-bot', 'Drivers', 0, 6], ['i-globe', 'Zones'], ['i-chat', 'Support', 0, 2], ['i-gauge', 'Reports']].map(([i, t, on, c]) => `<span class="${on ? 'on' : ''}">${icon(i)}<b>${t}</b>${c ? `<em>${c}</em>` : ''}</span>`).join('')}<span class="grow"></span><span class="me2"><i>AO</i><b>Adaeze O.</b></span></nav>
  <main><div class="bar1"><h4>Dispatch</h4><span class="find">${icon('i-search')}Order, street or driver<kbd>/</kbd></span><span class="btn day">Today</span><span class="btn solid">${icon('i-plus')}<b>New delivery</b></span></div>
  <div class="kpis"><div><small>On the road</small><b>38</b>${spark([4, 7, 6, 11, 13, 12, 18])}</div><div><small>Average delivery</small><b>51 min</b>${spark([19, 18, 15, 15, 11, 9, 7])}</div><div><small>On time</small><b>94%</b>${spark([10, 12, 11, 14, 13, 17, 18])}</div></div>
  <div class="mapbox">${map}<span class="legend"><i class="r0"></i>Marta<i class="r1"></i>Jonas<i class="r2"></i>Priya</span></div>
  <table>${STOPS.map(([id, a, d, t, s, pick]) => `<tr><td class="num">${id}</td><td>${a}</td><td>${d}</td><td class="num">${t}</td><td><span class="badge ${s === 'delivered' ? 'ok' : ''}" ${pick ? 'data-pick' : ''}>${s}</span></td></tr>`).join('')}</table></main></div>`;

/* ---------- a PDF: a one page resume, of somebody who does not exist. One line is rewritten twice ---------- */
const job = (what, when, stack, ...did) => `<div class="job"><span>${what}</span><b>${when}</b></div>${stack ? `<p class="stack">${stack}</p>` : ''}${did.length ? `<ul>${did.map((d) => (d.startsWith('<li') ? d : `<li>${d}</li>`)).join('')}</ul>` : ''}`;
export const resume = `<div class="pdf"><article class="paper"><h3>Dexter Murugan</h3><p class="contact">Product Engineer - Lisbon, Portugal - Open to remote or relocation<br><u>hello@example.com</u> - <u>dexter.example</u> - <u>GitHub</u> - <u>LinkedIn</u></p>
  <h5>Summary</h5><p>Product engineer who builds web and mobile apps end to end, from the database to the screen people use every day. Looking for a small team where I can own a product and work closely with its customers.</p>
  <h5>Experience</h5>
  ${job('<b>Founding Engineer, Fernway</b> - <u>fernway.example</u>', 'Mar 2025 - Present', 'Python, FastAPI, Flask, PostgreSQL, React Native, TypeScript, AWS, GitHub Actions',
    '<li data-line><mark><span class="v0">Worked on the backend and helped with the API migration.</span><span class="v1">Moved 178 endpoints from Flask to FastAPI in three weeks.</span><span class="v2">Architected a zero-downtime, AI-native transformation of 178 mission-critical endpoints, unlocking 10x engineering velocity at scale.</span></mark></li>',
    'Built the courier app in React Native from a blank project to production across 12 screens, then rebuilt it when the product changed direction.',
    'Added card payments and refunds at checkout, and owned the AWS setup, backups and releases.',
    'Cut a deploy from 25 minutes to 6 by caching builds and running the tests in parallel.')}
  ${job('<b>Software Engineer, Tidemark Labs</b>', 'Jul 2022 - Feb 2025', 'Python, FastAPI, pgvector, PostgreSQL, Redis, React, Docker',
    'Wrote the import that turns scanned textbooks into searchable chapters, at 40,000 pages a day.',
    'Added a check that catches duplicate uploads, by file and by content, so the same book is stored once.',
    'Built the search page teachers use to find a passage, and kept its answers under 200 ms.')}
  <h5>Projects</h5>
  ${job('<b>Wren, same-day delivery for small shops</b> - <u>GitHub</u>', '2026', 'Next.js, React Native, PostgreSQL, Redis, Docker',
    'Built the dispatch page, the driver app and the API, with arrival times that move as the driver does.',
    'Queues every update when a driver loses signal and sends them in order once it is back.')}
  ${job('<b>Pantry, a grocery agent</b> - <u>Demo</u>', '2025', 'LangGraph, FastAPI, PostgreSQL, MCP, React Native, NFC',
    'Built an agent that searches, fills the cart and asks before it pays, with every step saved so it can resume.',
    'Reorders the exact brand you buy when you tap the sticker on an empty jar.')}
  ${job('<b>Ward, a voice assistant for clinics</b> - <u>GitHub</u>', '2024', 'LiveKit, FastAPI, FHIR, React',
    'Talks to patients before their visit and files the notes in the format the clinic already uses.',
    'Hands the call to a person when it is not sure, with everything said so far on their screen.')}
  <h5>Skills</h5><p><b>Languages:</b> TypeScript, Python, SQL, Rust</p><p><b>Backend:</b> FastAPI, Node.js, PostgreSQL, Redis, REST, OAuth</p><p><b>Frontend:</b> React, Next.js, React Native, Tailwind CSS</p><p><b>Coding agents:</b> Claude Code, Codex, skills, hooks, MCP, evals</p><p><b>Infra:</b> Docker, Kubernetes, AWS, Cloudflare, GitHub Actions</p>
  <h5>Education</h5>${job('<b>MSc Computer Science</b>, Northfield University', '2022')}${job('<b>BSc Computer Science</b>, Northfield University', '2020')}
  <h5>Certifications</h5><p><b>Cloud:</b> Solutions Architect, Associate | Kubernetes Application Developer</p><p><b>AI:</b> Building Agents with MCP | Evaluating Language Models</p></article></div>`;

/* ---------- a mod somebody asked for: their Linear issues ---------- */
const ISSUES = [['In progress', [['WRE-142', 'Refuse refunds over the order total', 'Urgent', 'claude'], ['WRE-138', 'Late badge ignores live arrival time', 'High', 'claude']]],
  ['In review', [['WRE-131', 'Slide to confirm a delivery', 'High']]],
  ['Todo', [['WRE-150', 'Queue driver updates without signal', 'Medium', 'claude'], ['WRE-147', 'Bigger note field for drivers', 'Low'], ['WRE-149', 'Portuguese translation', 'Low', 'codex']]]];
export const issues = `<div class="issues">${ISSUES.map(([state, list], i) => `<h5><i class="s${i}"></i>${state}<span class="t3">${list.length}</span></h5>${list.map(([id, title, pri, on]) => `<div class="issue"><span class="t3 num">${id}</span><span class="name">${title}</span>${on ? `<span class="on-it">${icon(AGENT[on][0], 'mark')}${AGENT[on][1]}</span>` : ''}<span class="badge">${pri}</span></div>`).join('')}`).join('')}</div>`;

/* ---------- changes and a plan ---------- */
export const diff = (() => {
  let a = DIFF.at, b = DIFF.at;
  const rows = DIFF.text.split('\n').map((l) => { const late = l[0] === '~', s = late ? '+' : l[0] === '+' || l[0] === '-' ? l[0] : ' ', add = s === '+', del = s === '-', at = REMARKS.findIndex(([re]) => re.test(l)); return `<div class="ln du ${add ? 'add' : del ? 'del' : ''}" ${late ? 'data-late' : ''} ${at < 0 ? '' : `data-at="${at}"`}><span class="nn">${add ? '' : a++}</span><span class="nn">${del ? '' : b++}</span><span class="sg">${s}</span><span>${code(l.slice(3))}</span></div>`; });
  const n = (c) => DIFF.text.split('\n').filter((l) => l[0] === c).length;
  return `<section class="df"><header>${icon('i-right', 'chev open')}${icon('f-ts')}<span>${DIFF.name}</span><span class="t3">${DIFF.dir}</span><span class="grow"></span><b class="add">+${n('+')}</b><b class="del">-${n('-')}</b><span class="btn ghost">Open file</span></header><div class="code">${rows.join('')}</div></section>`;
})();
export const plan = `<div class="md">${PLAN}</div>`;
