// Two wired agents: Claude Code writes, Codex reviews, and the finding travels between them.
import { agents, docked, lay, loop } from './kit.js';

const PANES = {
  writer: { agent: 'claude', sub: '~/wren', x: 24, y: 22, w: 450, h: 446 },
  reviewer: { agent: 'codex', sub: '~/wren', x: 530, y: 50, w: 450, h: 446 },
};
// Each `send` ends as the message lands in the other pane; the `wait` lines and the [seconds] keep the two in step.
export const SCRIPTS = {
  writer: `> Add rate limiting to /login. The Codex agent you're wired to is your reviewer. [3s]
read src/routes/login.ts
edit src/routes/login.ts
  + use("/login", limit({ max: 5 }));
$ canopy send t2 "Please review my diff" [2s]
$ canopy wait t2 [7.6s]
<< <hc from="t2 reviewer">One office shares one address. Count per account too.</hc>
* Good catch. Counting per account as well.
edit src/routes/login.ts
  + limit.by((r) => r.ip + r.email);
$ canopy send t2 "Fixed, please look again" [2s]
$ canopy wait t2 [5.6s]
<< <hc from="t2 reviewer">No findings left.</hc>
* Login is limited to 5 tries a minute, per account. Codex has no findings left.`,
  reviewer: `wait 10
<< <hc from="t1 writer">Please review my diff</hc>
$ git diff src/routes/login.ts [2.6s]
* One finding. An office shares one address, so one person could lock everyone out.
$ canopy send t1 "One office shares one address. Count per account too." [2s]
done
wait 4
<< <hc from="t1 writer">Fixed, please look again</hc>
$ git diff src/routes/login.ts [2.4s]
$ canopy send t1 "No findings left." [2s]
* No findings left.`,
};

export default function wire(root) {
  root.innerHTML = docked(PANES);
  lay(root, PANES, [['writer', 'reviewer']]);
  const both = agents(root, PANES, SCRIPTS);
  const end = Math.max(...both.map((a) => a.end));
  let before = 0;
  return loop(root, end + 6, end + 1, (t, dt) => {
    for (const a of both) t < before ? a.seek(0) : a.step(dt);
    before = t;
  });
}
