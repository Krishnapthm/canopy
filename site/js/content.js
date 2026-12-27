// What the panes show. One made-up product runs through the page: wren, same-day delivery for small shops,
// with a dispatch web app, a driver app and an API. Every agent works on something different.

/* ---------- agent sessions (the script language is described in tui.js) ---------- */
export const SESSIONS = {
  // Both of these open mid-task, long after they started, and then talk to each other (see HOOKS.release).
  release: { kind: 'claude', age: 398, tokens: 214000, script: `> Get release 2.4 ready. One helper per part, then tell me what is left.
agent Changes: List what changed since 2.3 [5s]
agent Tests: Run the whole suite [6s]
read CHANGELOG.md
read services/api/refund.ts
* 31 changes since 2.3. The refund code is the risky part.
edit services/api/refund.ts
  + if (input.amount > order.total - refunded) {
  +   throw new RefundTooLarge(order.id);
  + }
$ pnpm test refund [2s]
* Refunds over the order total are refused now.
edit apps/driver/about.tsx
  - <Text>Version 2.3</Text>
  + <Text>Version {app.version}</Text>
$ pnpm test [4s]
* 214 tests pass. I want a second pair of eyes on the refund before I call it done.
here
$ canopy send t2 "Read my refund diff" [1.6s]
$ canopy wait t2 [5s]
* Codex is right, two refunds at once can both pass the check. Locking the order row.
edit services/api/refund.ts
  - const order = await tx.get(orders, input.order);
  + const order = await tx.lock(orders, input.order);
$ canopy send t2 "Fixed, please look again" [1.4s]
$ canopy wait t2 [3.5s]
* Codex has no more findings. 2.4 is ready to tag.` },

  search: { kind: 'codex', age: 371, tokens: 231000, script: `> Delivery search takes 900 ms on staging. Find out why.
$ rg -n "searchDeliveries" services/api
$ psql "$STAGING_URL" -c "explain analyze select ..." [2.4s]
* It reads all 1.2 million rows on every key press. The address column has no index.
edit services/api/migrations/014_search.sql
  + create extension if not exists pg_trgm;
  + create index concurrently deliveries_address
  +   on deliveries using gin (address gin_trgm_ops);
ask pnpm migrate --env staging [2s]
$ pnpm bench search [2s]
* Search now answers in 31 ms on staging.
read apps/web/app/orders/search.tsx
edit apps/web/app/orders/search.tsx
  - onChange={(e) => search(e.target.value)}
  + onChange={(e) => later(e.target.value, 150)}
$ pnpm test search [2s]
* It also waits for a pause in typing before asking.
wait 6
<< Read my refund diff
$ git diff services/api/refund.ts [1.6s]
* One finding. Two refunds at once can both pass your check. Lock the order row.
$ canopy send t1 "Lock the order row, two refunds can race" [1.4s]
wait 4.6
<< Fixed, please look again
$ git diff services/api/refund.ts [1.4s]
* No findings left.` },

  eta: { kind: 'claude', script: `^ Keep the dispatch page open next to you.
$ canopy pane new browser localhost:3000/dispatch --wire [1s]
* It is open and wired to me. Click anything you want changed.
done
wait 6
^ @localhost:3000/dispatch span.badge "on time"  Marta is 12 minutes behind. This should say late.
search on time
read apps/web/lib/eta.ts
* The badge compares against the time we promised in the morning, so it never sees a delay.
edit apps/web/lib/eta.ts
    export function status(stop: Stop) {
  -   return plan > now() ? "on time" : "late";
  +   const late = minutes(stop.eta - stop.planned);
  +   if (late > 5) return \`\${late} min late\`;
  +   return "on time";
    }
$ pnpm test eta [1.6s]
* Fixed. The badge now uses the live arrival time. Checking it on a phone too.
$ canopy do canvas.browser_viewport '{"size":"mobile"}' [2.4s]
$ canopy pane shot p4 [1.8s]
* The table runs off the right edge on a phone. I will stack its rows.
edit apps/web/app/dispatch/table.css
  + @media (width < 480px) { tr { display: grid; } }
$ canopy pane shot p4 [1.6s]
* Everything fits now.` },

  slide: { kind: 'claude', script: `^ Open the driver app in the simulator.
$ canopy pane new sim booted --wire [1s]
$ pnpm ios [1.4s]
* It is running on iPhone 17 Pro. Draw on it if something is off.
done
wait 6
^ iPhone 17 Pro, marked area at 24,766 354x64  Too easy to hit by accident. Make it a slide.
read apps/driver/stop.tsx
edit apps/driver/stop.tsx
  - <Button onPress={confirm}>Delivered</Button>
  + <Slide onDone={confirm}>Slide when delivered</Slide>
$ canopy pane swipe p6 60 798 340 798 300 [2.2s]
* The slide works. Now the rest of the stop, the way a driver would.
$ canopy pane tap p6 201 604 [2.2s]
$ canopy pane type p6 "left with neighbour" [2.6s]
$ canopy pane read p6 [1.2s]
* One more bug. The note is cut off after 12 letters.
edit apps/driver/note.tsx
  - <Text numberOfLines={1}>{note}</Text>
  + <Text>{note}</Text>
* Done. A tap no longer confirms anything, and the note shows in full.` },

  worker: { kind: 'codex', start: 9, script: `> The worker keeps restarting. You are wired to the compose logs, find out why.
$ canopy pane read p7 [1.4s]
* It runs out of memory on the nightly export, not on deliveries.
read services/worker/export.ts
edit services/worker/export.ts
  - const rows = await db.all(EXPORT);
  - await upload(toCsv(rows));
  + for await (const batch of db.stream(EXPORT, 500)) {
  +   await upload.write(toCsv(batch));
  + }
$ docker compose restart worker [2.2s]
* The export streams now. Memory stays near 90 MB and the worker has not restarted since.` },

  resume: { kind: 'claude', cwd: '~/resume', script: `wait 7
^ resume.pdf, page 1  > Responsible for various improvements to the dispatch system.  What should I change here?
search dispatch notes/2025.md
read resume.typ
* That line says nothing. Your notes have the real numbers, so I will use them.
edit resume.typ
  - Responsible for various improvements to the
  - dispatch system.
  + Cut the average delivery from 74 to 51 minutes
  + by rewriting how dispatch groups its stops.
$ typst compile resume.typ [1.2s]
* Rewritten. The PDF beside me is already the new one.` },

  maker: { kind: 'claude', start: 5, cwd: '~/.config/canopy', script: `> Refer to the Linear API docs and build me a pane with all the issues assigned to me.
read linear.app/developers/graphql [1.8s]
read AGENTS.md
write mods/linear/mod.json +4
write mods/linear/main.js +58
$ canopy check mods/linear [1.2s]
$ canopy pane new mod:linear --wire [1.4s]
* Your pane is open and wired to me. It lists every issue assigned to you, and any agent you wire to it can read them.` },

  offline: { kind: 'claude', start: 8, script: `> Drivers lose signal in tunnels. Queue their updates until it is back.
think 2
plan [>] Store updates on the phone | [ ] Send them in order | [ ] Show what is waiting
write apps/driver/queue.ts +38
$ pnpm test queue [2s]
plan [x] Store updates on the phone | [>] Send them in order | [ ] Show what is waiting
edit apps/driver/sync.ts
  + for (const update of await queue.all()) {
  +   await send(update);
  +   await queue.drop(update.id);
  + }
$ pnpm test sync [3s]
plan [x] Store updates on the phone | [x] Send them in order | [>] Show what is waiting
think 30` },

  flaky: { kind: 'codex', start: 6, script: `> The refund test fails one time in ten. Find the race.
$ pnpm test refund --repeat 50 [3s]
* It fails when the webhook lands before the refund row is written.
edit services/api/refund.ts
  + await db.tx(async (tx) => {
      const refund = await tx.insert(refunds, input);
      await stripe.refund(refund.id);
  + });
$ pnpm test refund --repeat 200 [4s]
* 200 of 200 pass.` },

  plan: { kind: 'claude', mode: 'plan', script: `> Add partial refunds. Plan it first.
read services/api/refund.ts
search refund
read apps/web/app/orders/refund.tsx
* Refunds are whole-order only today, and none of them stores an amount.
read services/api/schema.ts
search stripe.refunds
$ git log --oneline -3 -- services/api [1.1s]
planned
wait 7
<< Also refuse it after 90 days.
think 1.5
planned
wait 20` },

  mail: { kind: 'claude', start: 5, script: `> The receipt email breaks in Outlook. Fix it and send me one.
read apps/web/emails/receipt.tsx
edit apps/web/emails/receipt.tsx
  - <div style={{ display: "grid" }}>
  + <table width="100%" role="presentation">
$ pnpm mail send receipt --to me [1.8s]
* Sent. It holds together in Outlook, Gmail and Apple Mail.` },

  types: { kind: 'codex', start: 7, script: `> Turn on strict mode in the driver app.
$ pnpm tsc --strict --noEmit [2.6s]
* 41 errors in 9 files. Most are missing null checks in the map.
write apps/driver/map/region.ts +12
write apps/driver/map/pins.ts +18
$ pnpm tsc --strict --noEmit [2.4s]
* Strict mode is on, with no errors and no casts.` },

  images: { kind: 'claude', start: 6, script: `> Product photos make the orders page slow. Fix that.
$ du -sh apps/web/public/photos
* 48 MB for 60 photos, all of them sent at full size.
write apps/web/lib/photo.tsx +22
edit apps/web/app/orders/row.tsx
  - <img src={photo} />
  + <Photo src={photo} width={96} />
$ pnpm build [3s]
* The page went from 11 MB to 380 kB.` },

  copy: { kind: 'codex', start: 5, script: `> Translate the driver app to Portuguese.
search <Text> apps/driver
write apps/driver/i18n/pt.json +84
$ pnpm test i18n [2.2s]
* 84 strings translated. I left three questions for you as comments, they depend on tone.` },
};

/* ---------- the file tree. A folder that opens, and every file with text here, can be used ---------- */
export const FILES = {
  'eta.ts': `import type { Stop } from "./types";

const MINUTE = 60_000;
const minutes = (ms: number) => Math.round(ms / MINUTE);

/** What the badge on the dispatch page says. */
export function status(stop: Stop) {
  const late = minutes(stop.eta - stop.planned);
  return late > 5 ? \`\${late} min late\` : "on time";
}

/** Moves every later stop when one runs over. */
export function shift(stops: Stop[], from: number, by: number) {
  return stops.map((stop, i) =>
    i > from ? { ...stop, eta: stop.eta + by } : stop
  );
}`,
  'types.ts': `export type Stop = {
  id: string;
  address: string;
  /** When we promised to arrive. */
  planned: number;
  /** When we will, from the driver's position. */
  eta: number;
  state: "waiting" | "on the way" | "delivered";
};

export type Route = {
  driver: string;
  stops: Stop[];
};`,
  'page.tsx': `import { routes } from "@/lib/api";
import { Board } from "./board";
import { Map } from "./map";

export const metadata = { title: "Dispatch" };

export default async function Dispatch() {
  const today = await routes();
  return (
    <main className="dispatch">
      <Map routes={today} />
      <Board routes={today} />
    </main>
  );
}`,
  'board.tsx': `import { status } from "@/lib/eta";
import type { Route } from "@/lib/types";

export function Board({ routes }: { routes: Route[] }) {
  const stops = routes.flatMap((route) =>
    route.stops.map((stop) => ({ ...stop, driver: route.driver }))
  );
  return (
    <table>
      <tbody>
        {stops.map((stop) => (
          <tr key={stop.id}>
            <td>{stop.address}</td>
            <td>{stop.driver}</td>
            <td className="badge">{status(stop)}</td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}`,
  'stop.tsx': `import { Text, View } from "react-native";
import { Slide } from "./slide";
import { useStop } from "./use-stop";

export function StopScreen({ id }: { id: string }) {
  const { stop, confirm } = useStop(id);
  return (
    <View style={{ flex: 1, padding: 24 }}>
      <Text>{stop.address}</Text>
      <Text>{stop.note}</Text>
      <Slide onDone={confirm}>Slide when delivered</Slide>
    </View>
  );
}`,
  'queue.ts': `import * as Storage from "./storage";

type Update = { id: string; stop: string; at: number };

/** Updates made without a signal, oldest first. */
export const queue = {
  all: () => Storage.list<Update>("updates"),
  add: (update: Update) => Storage.push("updates", update),
  drop: (id: string) => Storage.remove("updates", id),
};`,
  'search.ts': `import { sql } from "./db";

export const searchDeliveries = (text: string) => sql\`
  select id, address, eta
  from deliveries
  where address ilike \${"%" + text + "%"}
  order by eta
  limit 20
\`;`,
  'refund.ts': `import { db, refunds } from "./db";
import { stripe } from "./stripe";

type Input = { order: string; amount: number };

export async function refund(input: Input) {
  return db.tx(async (tx) => {
    const row = await tx.insert(refunds, input);
    await stripe.refund(row.id, input.amount);
    return row;
  });
}`,
  'compose.yml': `services:
  api:
    build: services/api
    ports: ["4000:4000"]
    depends_on: [postgres, redis]
  worker:
    build: services/worker
    depends_on: [redis]
    mem_limit: 256m
  postgres:
    image: postgres:18
    volumes: ["data:/var/lib/postgresql"]
  redis:
    image: redis:8

volumes:
  data:`,
  'README.md': `# wren

Same-day delivery for small shops.

## Start

docker compose up
pnpm dev

The dispatch page is at localhost:3000/dispatch.
The driver app opens in the simulator with pnpm ios.`,
};
// [depth, name, kind, open]. A folder with nothing under it stays closed.
export const TREE = [
  [0, 'apps', 'd', 1], [1, 'driver', 'd', 1], [2, 'queue.ts', 'ts'], [2, 'stop.tsx', 'ts'],
  [1, 'web', 'd', 1], [2, 'board.tsx', 'ts'], [2, 'eta.ts', 'ts'], [2, 'page.tsx', 'ts'], [2, 'types.ts', 'ts'],
  [0, 'services', 'd', 1], [1, 'api', 'd', 1], [2, 'refund.ts', 'ts'], [2, 'search.ts', 'ts'], [1, 'worker', 'd'],
  [0, 'docs', 'd'], [0, 'scripts', 'd'], [0, 'tests', 'd'],
  [0, '.gitignore', 'git'], [0, 'AGENTS.md', 'md'], [0, 'compose.yml', 'toml'], [0, 'LICENSE', 'txt'], [0, 'package.json', 'json'], [0, 'pnpm-lock.yaml', 'lock'], [0, 'README.md', 'md'], [0, 'tsconfig.json', 'json'], [0, 'turbo.json', 'json'],
];

/* ---------- terminals that keep printing. {name|text} colours a run ---------- */
export const COMPOSE = [
  '{g|postgres-1}  | LOG:  database system is ready to accept connections',
  '{c|redis-1}     | * Ready to accept connections tcp',
  '{y|api-1}       | listening on :4000',
  '{m|worker-1}    | waiting for jobs',
  '{y|api-1}       | GET  /routes/today        {g|200}  12ms',
  '{y|api-1}       | POST /stops/8412/arrive   {g|201}  18ms',
  '{m|worker-1}    | job eta.recalculate 8412  {g|done} 41ms',
  '{c|redis-1}     | * Background saving started by pid 24',
  '{y|api-1}       | GET  /deliveries?q=mill   {g|200}  31ms',
  '{m|worker-1}    | job receipt.send 8409     {g|done} 212ms',
  '{y|api-1}       | POST /refunds             {r|409}   9ms',
  '{g|postgres-1}  | LOG:  checkpoint complete: wrote 118 buffers',
  '{y|api-1}       | GET  /metrics             {g|200}   2ms',
  '{m|worker-1}    | job export.nightly        {g|done} 3.8s',
];
export const NEXT = [
  '{d|$} pnpm dev', '', '  {b|▲ Next.js 16.1.0} (Turbopack)', '  - Local:    http://localhost:3000', '  - Network:  http://192.168.1.24:3000', '',
  '{g|✓} Ready in 612ms', '{d|○} Compiling /dispatch ...', '{g|✓} Compiled /dispatch in 840ms',
  'GET /dispatch {g|200} in 46ms', 'GET /api/routes {g|200} in 18ms', '{g|✓} Compiled in 74ms', 'GET /dispatch {g|200} in 31ms', 'GET /orders/8412 {g|200} in 52ms', '{g|✓} Compiled in 61ms',
];
export const TESTS = [
  '{d|$} pnpm test --watch', '', '{g|✓} eta.test.ts {d|(9 tests)} 41ms', '{g|✓} refund.test.ts {d|(14 tests)} 188ms', '{g|✓} queue.test.ts {d|(11 tests)} 63ms', '{g|✓} search.test.ts {d|(6 tests)} 97ms', '',
  ' Test Files  {g|4 passed} (4)', '      Tests  {g|40 passed} (40)', '   Duration  1.24s', '', '{g| PASS } Waiting for file changes...',
];
export const NOTE = `Before 2.4 goes out

1. Refuse refunds over the order total.
2. Late badge on the dispatch page.
3. Slide to confirm, not tap.
4. Ask two drivers to try it for a day.

Marta wants the note field bigger.`;

/* ---------- a diff: ' ' kept, '-' removed, '+' added ---------- */
export const DIFF = { name: 'refund.ts', dir: 'services/api', at: 11, text: `   type Input = { order: string; amount: number };

   export async function refund(input: Input) {
-    const row = await db.insert(refunds, input);
-    await stripe.refund(row.id);
-    return row;
+    return db.tx(async (tx) => {
+      const row = await tx.insert(refunds, input);
+      await stripe.refund(row.id, input.amount);
+      return row;
+    });
   }

   export const total = (rows: Refund[]) =>
     rows.reduce((sum, row) => sum + row.amount, 0);`.replace(/^ {3}/gm, '   ') };

export const PLAN = `<h1>Partial refunds</h1>
<p>Support can only refund a whole order today. Let them refund part of it, more than once, and never more than was paid.</p>
<h2>Steps</h2>
<ol><li>Store an amount with every refund.</li><li data-mark>Refuse a refund larger than what is left.</li><li>Add an amount field to the refund dialog.</li><li>Show past refunds on the order page.</li></ol>
<h2>Not now</h2>
<p>Refunding single items, and refunds in another currency.</p>
<h2>How to check it</h2>
<p>Refund 10 of a 45 order twice, then try 30. The last one must be refused, and the order page must list the first two.</p>`;
