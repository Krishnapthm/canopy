// What the panes show. One made-up product runs through the page: wren, same-day delivery for small shops,
// with a dispatch web app, a driver app and an API. Every agent works on something different.

/* ---------- agent sessions (the script language is described in tui.js) ---------- */
export const SESSIONS = {
  // Both of these open mid-task, long after they started, and then talk to each other (see HOOKS.release).
  // Messages between the two arrive as herdr-core delivers them: a prompt in <hc from="..."> tags.
  release: { kind: 'claude', age: 398, tokens: 214000, pace: .6, script: `> Get release 2.4 ready. One helper per part, then tell me what is left.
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
$ pnpm test [4s]
* 214 tests pass.
done
here
wait 1.8
> Before we tag 2.4, get a second pair of eyes on it. Ask Codex, I just wired it to you, to review my refund change. [4.4s]
$ canopy send t2 "Review my refund diff" [2s]
$ canopy wait t2 [9s]
<< <hc from="t2 reviewer">Two refunds at once can both pass your check. Lock the order row.</hc>
* Codex is right. Locking the order row.
edit services/api/refund.ts
  - const order = await tx.get(orders, input.order);
  + const order = await tx.lock(orders, input.order);
$ canopy send t2 "Fixed, please look again" [2s]
$ canopy wait t2 [7s]
<< <hc from="t2 reviewer">No findings left.</hc>
* Codex has no more findings. 2.4 is ready to tag.` },

  search: { kind: 'codex', age: 371, tokens: 231000, pace: .6, script: `> Delivery search takes 900 ms on staging. Find out why.
$ rg -n "searchDeliveries" services/api
$ psql "$STAGING_URL" -c "explain analyze select ..." [2.4s]
* It reads all 1.2 million rows on every key press. The address column has no index.
edit services/api/migrations/014_search.sql
  + create extension if not exists pg_trgm;
  + create index concurrently deliveries_address
  +   on deliveries using gin (address gin_trgm_ops);
$ pnpm bench search [2s]
* Search now answers in 31 ms on staging.
done
here
wait 4
<< <hc from="t1 lead">Review my refund diff</hc>
$ git diff services/api/refund.ts [3s]
* One finding. Two refunds at once can both pass your check. Lock the order row.
$ canopy send t1 "Lock the order row, two refunds can race" [2s]
done
wait 3.2
<< <hc from="t1 lead">Fixed, please look again</hc>
$ git diff services/api/refund.ts [3s]
$ canopy send t1 "No findings left" [2s]
* No findings left.` },

  // From here on every session opens in the middle of its work (`here`), so nobody meets a first prompt.
  eta: { kind: 'claude', age: 512, tokens: 164000, pace: .4, script: `> Rebuild the dispatch page: live map, driver routes, a badge on every stop.
read apps/web/app/dispatch/page.tsx
search routes(
edit apps/web/app/dispatch/map.tsx
  + {routes.map((route) => (
  +   <Path key={route.driver} d={line(route.stops)} />
  + ))}
* The map draws all three routes now. Next, the numbers on top.
edit apps/web/app/dispatch/kpis.tsx
  - <Stat label="On the road" value={0} />
  + <Stat label="On the road" value={live.length} />
  + <Stat label="On time" value={percent(onTime)} />
$ pnpm test dispatch [2s]
* 18 tests pass.
here
$ canopy pane read p4 [1.6s]
* The page is up beside me and reads live data. Click anything you want changed.
done
wait 6
^ @http://localhost:3000/dispatch <Board> apps/web/app/dispatch/board.tsx:12 "tr"\\n\\nMarta is 12 minutes behind. This should say late.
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

  slide: { kind: 'claude', age: 744, tokens: 198000, pace: .4, script: `> Build the stop screen for drivers. Map on top, the note and one button below.
read apps/driver/map/region.ts
write apps/driver/stop.tsx +86
write apps/driver/note.tsx +24
edit apps/driver/stop.tsx
  + <Turn distance={next.meters} street={next.street} />
  + <Note>{stop.note}</Note>
  + <Button onPress={confirm}>Delivered</Button>
$ pnpm test stop [2s]
* 12 tests pass. The dynamic island shows the minutes left while they drive.
edit apps/driver/island.tsx
  - <Island title="wren" />
  + <Island trailing={minutes(stop.eta)} />
here
$ pnpm ios [1.8s]
* It is running on iPhone 17 Pro, with today's route loaded.
done
wait 4
^ @shots/iphone-17-pro.png\\nAnnotated screenshot\\n\\nToo easy to hit by accident. Make it a slide.
read apps/driver/stop.tsx
edit apps/driver/stop.tsx
  - <Button onPress={confirm}>Delivered</Button>
  + <Slide onDone={confirm}>Slide when delivered</Slide>
$ canopy pane swipe p6 60 798 340 798 300 [5s]
* The slide works. Now the rest of the stop, the way a driver would.
$ canopy pane tap p6 201 604 [5s]
$ canopy pane type p6 "left with neighbour" [6s]
$ canopy pane read p6 [1.2s]
* One more bug. The note is cut off after 12 letters.
edit apps/driver/note.tsx
  - <Text numberOfLines={1}>{note}</Text>
  + <Text>{note}</Text>
* Done. A tap no longer confirms anything, and the note shows in full.` },

  worker: { kind: 'codex', age: 266, tokens: 97000, script: `> The worker keeps restarting. You are wired to the compose logs, find out why.
$ canopy pane read p9
$ docker inspect worker-1 --format "{{.State.OOMKilled}}"
* Docker killed it for memory, six times since midnight. Always during the nightly export, never on deliveries.
$ cat services/worker/export.ts
* The export loads every row before it writes one. 1.2 million rows do not fit in 256 MB.
here
$ canopy pane read p9 [1.4s]
edit services/worker/export.ts
  - const rows = await db.all(EXPORT);
  - await upload(toCsv(rows));
  + for await (const batch of db.stream(EXPORT, 500)) {
  +   await upload.write(toCsv(batch));
  + }
$ docker compose restart worker [2.2s]
$ docker stats worker-1 --no-stream [2s]
* The export streams now. Memory stays near 90 MB. Running a full night's export to be sure.
$ pnpm export:nightly --date yesterday [6s]
* 1.2 million rows in 41 seconds, and the worker never went over 94 MB.` },

  // The line it writes first is what the person asked for. Then they ask for more.
  resume: { kind: 'claude', hold: 8, beat: .4, cwd: '~/resume', age: 188, tokens: 61000, script: `> Update my resume. Add wren, and keep it on one page.
read resume.typ
read ~/wren/README.md
edit resume.typ
  + #project("Wren", "Same-day delivery for small shops")
  +   - Built the dispatch page, the driver app and the API.
$ typst compile resume.typ
* Wren is on the page and it all still fits.
done
here
wait 5.6
^ @resume.pdf page 1\\n> Worked on the backend and helped with the API migration.\\n\\nI moved 178 endpoints from Flask to FastAPI in three weeks. Write that here.
edit resume.typ [0.2s]
  - Worked on the backend and helped with the API migration.
  + Moved 178 endpoints from Flask to FastAPI in three weeks.
$ typst compile resume.typ [0.1s]
* Done. The line now says what you did.
done
> you're not larping enough. larp more [1.1s]
edit resume.typ [0.2s]
  - Moved 178 endpoints from Flask to FastAPI in three weeks.
  + Architected a zero-downtime, AI-native transformation
  + of 178 mission-critical endpoints, unlocking 10x
  + engineering velocity at scale.
$ typst compile resume.typ --pages 1 [0.1s]
* Done. You no longer move endpoints, you transform them.` },

  maker: { kind: 'claude', cwd: '~/.config/canopy', age: 341, tokens: 88000, script: `> Refer to the Linear API docs and build me a pane with all the issues assigned to me.
read linear.app/developers/graphql
read AGENTS.md
write mods/linear/mod.json +4
write mods/linear/main.js +58
$ canopy check mods/linear
$ canopy pane new mod:linear --wire
* Your pane is open and wired to me. It lists every issue assigned to you, and any agent you wire to it can read them.
> Show which agent has each one.
$ canopy pane list
* Every agent names its issue in its branch, so the pane can match them.
here
edit mods/linear/main.js
  + const on = agents.find((a) => a.branch.includes(issue.id));
  + row.append(on ? Badge(on.name) : Priority(issue));
$ canopy check mods/linear [2s]
* Three of your six issues have an agent on them right now.
think 2
edit mods/linear/main.js
  + row.onclick = () => canopy.focus(on.pane);
$ canopy check mods/linear [2s]
* Click one and the canvas takes you to its agent.` },

  flaky: { kind: 'codex', age: 318, tokens: 104000, script: `> The refund test fails one time in ten. Find the race.
$ pnpm test refund --repeat 50
* It fails when the webhook lands before the refund row is written.
$ cat services/api/webhooks/stripe.ts
edit services/api/refund.ts
  + await db.tx(async (tx) => {
      const refund = await tx.insert(refunds, input);
      await stripe.refund(refund.id);
  + });
$ pnpm test refund --repeat 200
* 200 of 200 pass here. The race was easier to hit on staging, so that is the real check.
here
$ pnpm build api [5s]
edit services/api/refund.test.ts
  + test("webhook first", () => race(webhook, refund));
$ pnpm test refund [9s]
ask pnpm test refund --env staging [14s]
$ pnpm test refund --env staging --repeat 200 [6s]
* 200 of 200 on staging too.` },

  plan: { kind: 'claude', mode: 'plan', age: 96, tokens: 48000, preview: ['Partial refunds', '', '1. Store an amount with every refund.', '2. Lock the order while a refund runs.', '3. Refuse a refund larger than what is left.', '4. Add an amount field to the refund dialog.', '5. Show past refunds on the order page.'], script: `> Add partial refunds. Plan it first.
read services/api/refund.ts
search refund
read apps/web/app/orders/refund.tsx
* Refunds are whole-order only today, and none of them stores an amount.
$ git log --oneline -20 -- services/api
* Somebody tried this in March and backed it out, two refunds could race. Looking at why before I plan the same thing again.
$ git show 4be1f02 --stat
agent API: Find every caller of refund()
agent Web: Map the refund dialog and its tests
* Nine callers, and only two of them know about amounts. The dialog is one component, so that part is small.
read services/api/schema.ts
read services/api/webhooks/stripe.ts
* Stripe already takes an amount. What is missing is a lock on the order, that is what went wrong in March.
here
think 0.8
planned
ask partial-refunds.md [7.6s]
<< @partial-refunds.md:9\\n"Refuse a refund larger than what is left."\\n\\nAlso refuse it after 90 days.
read services/api/orders.ts [1.2s]
think 1.3
planned
wait 5` },

  mail: { kind: 'claude', age: 203, tokens: 57000, script: `> The receipt email breaks in Outlook. Fix it and send me one.
read apps/web/emails/receipt.tsx
* Outlook ignores grid, so the totals fall under the items.
edit apps/web/emails/receipt.tsx
  - <div style={{ display: "grid" }}>
  + <table width="100%" role="presentation">
$ pnpm mail preview receipt
here
edit apps/web/emails/total.tsx
  - <span className="total">{total}</span>
  + <td align="right">{total}</td>
$ pnpm mail preview receipt --client outlook [4s]
* The totals line up in Outlook now. Checking the others.
$ pnpm mail preview receipt --client gmail,apple [6s]
$ pnpm mail send receipt --to me [2s]
* Sent. It holds together in Outlook, Gmail and Apple Mail.` },

  dark: { kind: 'codex', age: 581, tokens: 176000, script: `> Add dark mode to the driver app.
$ rg -c "#[0-9a-f]{6}" apps/driver
* 41 colours are written straight into 9 files. They have to come from the theme first.
edit apps/driver/theme.ts
  + export const dark = {
  +   paper: "#131312",
  +   ink: "#eeece6",
  + };
$ rg -c "#[0-9a-f]{6}" apps/driver
* 12 left, all in the map.
here
edit apps/driver/map/pins.ts
  - fill: "#1b1a17",
  + fill: theme.ink,
$ pnpm test map [6s]
* 4 left.
edit apps/driver/map/route.ts
  - stroke: "#315bc5",
  + stroke: theme.route,
  + casing: theme.paper,
$ pnpm test map [6s]
$ pnpm test driver [5s]
* Dark mode is on. It follows the phone, and the map has its own dark style.` },

  images: { kind: 'claude', age: 149, tokens: 39000, script: `> Product photos make the orders page slow. Fix that.
$ du -sh apps/web/public/photos
* 48 MB for 60 photos, all of them sent at full size.
write apps/web/lib/photo.tsx +22
here
edit apps/web/app/orders/row.tsx
  - <img src={photo} />
  + <Photo src={photo} width={96} />
$ pnpm build [4s]
* The page went from 11 MB to 380 kB. The first photo still waits for the script, so I will preload it.
edit apps/web/app/orders/page.tsx
  + <link rel="preload" as="image" href={first} />
$ pnpm build [4s]
* It paints in 0.8 seconds, down from 4.1.` },

  copy: { kind: 'codex', age: 232, tokens: 71000, script: `> Translate the driver app to Portuguese.
$ rg "<Text>" apps/driver --count
* 84 strings in 11 files.
write apps/driver/i18n/pt.json +84
here
$ pnpm test i18n [3s]
edit apps/driver/i18n/pt.json
  - "slide": "Deslize para entregar",
  + "slide": "Deslize quando entregar",
$ canopy pane shot p3 [2s]
* Two buttons were too narrow for Portuguese. Letting them wrap.
edit apps/driver/button.tsx
  + flexShrink: 1,
$ pnpm test i18n [3s]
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
  /** How many are still waiting, for the badge. */
  size: async () => (await queue.all()).length,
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
  '.gitignore': `node_modules
.next
.turbo
dist
coverage
apps/driver/ios/build
.env
.env.*
!.env.example`,
  'AGENTS.md': `# wren

Same-day delivery for small shops. pnpm workspaces, one app per folder in apps.

## Rules

- Run pnpm test for the package you touched before you say it is done.
- Money is always in cents. Never use floats for it.
- Lock the order row before you change a refund.
- Check driver screens in the simulator, not only in tests.
- Never run a migration on staging without asking.`,
  'LICENSE': `MIT License

Copyright (c) 2026 wren

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in
all copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND.`,
  'package.json': `{
  "name": "wren",
  "private": true,
  "packageManager": "pnpm@10.12.1",
  "scripts": {
    "dev": "turbo dev",
    "build": "turbo build",
    "test": "vitest",
    "ios": "pnpm --filter driver ios",
    "bench": "tsx scripts/bench.ts"
  },
  "devDependencies": {
    "tsx": "^4.20.0",
    "turbo": "^2.5.0",
    "typescript": "^5.9.0",
    "vitest": "^4.0.0"
  }
}`,
  'pnpm-lock.yaml': `lockfileVersion: '9.0'

settings:
  autoInstallPeers: true
  excludeLinksFromLockfile: false

importers:

  .:
    devDependencies:
      tsx:
        specifier: ^4.20.0
        version: 4.20.3
      turbo:
        specifier: ^2.5.0
        version: 2.5.4
      typescript:
        specifier: ^5.9.0
        version: 5.9.2`,
  'tsconfig.json': `{
  "compilerOptions": {
    "target": "ES2023",
    "module": "ESNext",
    "moduleResolution": "bundler",
    "jsx": "react-jsx",
    "strict": true,
    "noUncheckedIndexedAccess": true,
    "skipLibCheck": true,
    "paths": { "@/*": ["./apps/web/*"] }
  },
  "exclude": ["node_modules", "dist"]
}`,
  'turbo.json': `{
  "tasks": {
    "build": {
      "dependsOn": ["^build"],
      "outputs": [".next/**", "dist/**"]
    },
    "dev": { "cache": false, "persistent": true },
    "test": { "dependsOn": ["^build"] }
  }
}`,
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
  '{d|$} docker compose up',
  '{g|✓} Network wren_default       {d|Created}',
  '{g|✓} Container postgres-1       {d|Started}',
  '{g|✓} Container redis-1          {d|Started}',
  '{g|✓} Container worker-1         {d|Started}',
  '{g|✓} Container api-1            {d|Started}',
  '',
  '{g|postgres-1}  | LOG:  database system is ready to accept connections',
  '{c|redis-1}     | * Ready to accept connections tcp',
  '{m|worker-1}    | waiting for jobs',
  "{y|api-1}       | {y|WARNING:}  WatchFiles detected changes in 'refunds.py'",
  '{y|api-1}       | {g|INFO:}     Shutting down',
  '{y|api-1}       | {g|INFO:}     Application startup complete.',
  // Requests from here on: these repeat.
  '{y|api-1}       | GET  /routes/today        {g|200}  12ms',
  '{y|api-1}       | POST /stops/8412/arrive   {g|201}  18ms',
  '{m|worker-1}    | job eta.recalculate 8412  {g|done} 41ms',
  '{y|api-1}       | PUT  /stops/8412/note     {g|200}  14ms',
  '{y|api-1}       | GET  /deliveries?q=mill   {g|200}  31ms',
  '{m|worker-1}    | job receipt.send 8409     {g|done} 212ms',
  '{y|api-1}       | POST /refunds             {r|409}   9ms',
  '{y|api-1}       | PUT  /drivers/6/location  {g|200}   6ms',
];
export const NEXT = [
  '{d|$} pnpm dev', '  {b|▲ Next.js 16.1.0} (Turbopack)', '  - Local:    http://localhost:3000', '{g|✓} Ready in 612ms', '{g|✓} Compiled /dispatch in 840ms',
  // Requests from here on: these repeat.
  'GET /dispatch {g|200} in 46ms', 'GET /api/routes {g|200} in 18ms', 'PUT /api/stops/8412 {g|200} in 24ms', 'GET /orders/8412 {g|200} in 52ms', 'POST /api/refunds {r|409} in 12ms', 'PUT /api/drivers/6 {g|200} in 21ms',
];
export const TESTS = [
  '{d|$} pnpm test --watch', '', '{g|✓} eta.test.ts {d|(9 tests)} 41ms', '{g|✓} refund.test.ts {d|(14 tests)} 188ms', '{g|✓} queue.test.ts {d|(11 tests)} 63ms', '{g|✓} search.test.ts {d|(6 tests)} 97ms', '',
  'Test Files  {g|4 passed} (4)', 'Tests       {g|40 passed} (40)', 'Duration    1.24s', '', '{g|PASS} Waiting for file changes...',
  // Saves by the agents keep it running from here.
  '', '{c|RERUN} services/api/refund.ts', '{g|✓} refund.test.ts {d|(15 tests)} 176ms', 'Tests       {g|41 passed} (41)', '', '{c|RERUN} apps/web/lib/eta.ts', '{g|✓} eta.test.ts {d|(9 tests)} 38ms', 'Tests       {g|41 passed} (41)',
];
export const NOTE = `Before 2.4 goes out

1. Refuse refunds over the order total.
2. Late badge on the dispatch page.
3. Slide to confirm, not tap.
4. Ask two drivers to try it for a day.

Marta wants the note field bigger.`;

/* ---------- a diff: ' ' kept, '-' removed, '+' added. '~' waits until the agent has read the comments ---------- */
export const DIFF = { name: 'refund.ts', dir: 'services/api', at: 6, text: `   type Input = { order: string; amount: number };

   export async function refund(input: Input) {
-    const row = await db.insert(refunds, input);
-    await stripe.refund(row.id);
-    return row;
+    return db.tx(async (tx) => {
+      const order = await tx.lock(orders, input.order);
+      if (input.amount > left(order)) {
+        throw new RefundTooLarge(order.id);
+      }
+      const row = await tx.insert(refunds, input);
+      await stripe.refund(row.id, input.amount);
~      await tx.update(refunds, row.id, { sent: 1 });
+      return row;
+    });
   }

-  export const total = (rows: Refund[]) =>
-    rows.reduce((sum, row) => sum + row.amount, 0);
+  /** What can still be refunded. */
+  export const left = (order: Order) =>
+    order.total - sum(order.refunds);

   export async function history(order: string) {
     return db.all(refunds, { order });
   }

   export async function byDriver(driver: string) {
     return db.all(refunds, { driver });
   }` };
// The two comments: the line each one is on, what it says, and what that line becomes.
export const REMARKS = [
  [/RefundTooLarge/, 'Tell support how much is left.', '      throw new RefundTooLarge(left(order));'],
  [/stripe\.refund\(row\.id, /, 'If Stripe times out we lose track of this one.'],
];

export const PLAN = `<h1>Partial refunds</h1>
<p>Support can only refund a whole order today. Let them refund part of it, more than once, and never more than was paid. March's try was backed out because two refunds could race, so the order is locked first.</p>
<h2>Steps</h2>
<ol><li>Store an amount with every refund, and fill in the old ones.</li><li>Lock the order while a refund runs.</li><li><mark data-mark>Refuse a refund larger than what is left.</mark></li><li class="late">Refuse a refund after 90 days.</li><li>Add an amount field to the refund dialog.</li><li>Show past refunds on the order page.</li></ol>
<h2>What changes</h2>
<table><tr><td>services/api/refund.ts</td><td>amount, lock, limit</td></tr><tr><td>services/api/schema.ts</td><td>one column, one migration</td></tr><tr><td>apps/web/orders/refund.tsx</td><td>the amount field</td></tr></table>
<h2>Not now</h2>
<p>Refunding single items, and refunds in another currency.</p>
<h2>How to check it</h2>
<p>Refund 10 of a 45 order twice, then try 30. The last one must be refused, and the order page must list the first two.</p>`;
