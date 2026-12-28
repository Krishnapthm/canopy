// Two agents get introduced: the pointer drags a + dot from Claude Code onto Codex, then Claude Code asks for a
// review over the new wire and gets a finding back. Nothing but the two panes, their dots and the wire.
import { agents, bare, lay, loop, P } from './kit.js';

const PANES = {
  writer: { agent: 'claude', sub: '~/wren', x: 44, y: 48, w: 560, h: 352 },
  reviewer: { agent: 'codex', sub: '~/wren', x: 296, y: 520, w: 560, h: 352 },
};
// Both open on finished work, at `here`. The waits and the [seconds] make each `send` end as it lands in the other pane.
const SCRIPTS = {
  writer: `> Add rate limiting to /login.
read src/routes/login.ts
edit src/routes/login.ts
  + use("/login", limit({ max: 5, window: "1m" }));
* Login now allows 5 tries a minute.
done
wait 1
here
wait 4.6
> Ask the agent you're wired to for a review.
$ canopy send t2 "Please review my diff" [2s]
$ canopy wait t2 [6.5s]
<< <hc from="t2 codex">Limit per account, not per office.</hc>
* Good catch. Counting per account now.
edit src/routes/login.ts
  + limit.by((req) => req.body.email);`,
  reviewer: `> Read how login works.
read src/routes/login.ts
* Login checks the password, then starts a session. Ready to review.
done
wait 1
here
wait 9.9
<< <hc from="t1 claude">Please review my diff</hc>
$ git diff src/routes/login.ts [2.6s]
* One finding. An office shares one address, so one person could lock everyone out.
$ canopy send t1 "Limit per account, not per office." [2s]`,
};

const ease = (t, a, b) => { const p = Math.min(1, Math.max(0, (t - a) / (b - a))); return p * p * (3 - 2 * p); };
const between = ([x, y], [u, v], p) => [x + (u - x) * p, y + (v - y) * p];
const REST = [130, 640], DOT = [324, 401], DROP = [576, 548], AWAY = [760, 446];

export default function wire(root) {
  root.innerHTML = bare(PANES);
  const canvas = lay(root, PANES, [['writer', 'reviewer']]);
  const both = agents(root, PANES, SCRIPTS);
  const { g } = canvas.wires['writer-reviewer'], world = root.querySelector('.world');
  world.insertAdjacentHTML('beforeend', P.pointer);
  const pointer = world.querySelector('.ptr');
  const line = canvas.svg.appendChild(document.createElementNS('http://www.w3.org/2000/svg', 'path'));
  line.setAttribute('class', 'live');
  const end = Math.max(...both.map((a) => a.end - a.here));
  let before = Infinity;
  return loop(root, end + 6, end + 1, (t, dt) => {
    for (const a of both) t < before ? a.seek(a.here + t) : a.step(dt);
    before = t;
    const at = t < 1.6 ? between(REST, DOT, ease(t, .6, 1.6)) : t < 4 ? between(DOT, DROP, ease(t, 2, 3.4)) : between(DROP, AWAY, ease(t, 4, 4.9));
    const wired = t >= 3.7, dragging = t >= 2 && !wired, middle = (DOT[1] + at[1]) / 2;
    pointer.style.transform = `translate(${at[0]}px,${at[1]}px)`;
    pointer.style.opacity = 1 - ease(t, 4.9, 5.4);
    pointer.classList.toggle('link', t >= 1.5 && t < 4);
    g.style.display = wired ? '' : 'none';
    line.setAttribute('d', dragging ? `M${DOT}C${DOT[0]},${middle} ${at[0]},${middle} ${at}` : '');
  });
}
