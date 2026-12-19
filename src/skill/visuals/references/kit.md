# The visuals kit

Every starter links `../kit.css`, which Canopy writes into `.canopy/visuals/`. It gives you
tokens and a few classes, so a page looks considered in light and dark without CSS of your
own. Use them and add little. Your own `<style>` should use the tokens too.

## Tokens

| Group | Tokens |
|---|---|
| Surfaces | `--page` (body), `--surface` (panels, nodes), `--sunken` (wells, selected rows) |
| Ink | `--text`, `--muted` (secondary), `--faint` (disabled only, too light for reading) |
| Lines | `--border` (boxes), `--line` (dividers, gridlines), `--axis` (chart axes, arrows) |
| Accent | `--accent` with `--on-accent` for text on it. One accent per visual |
| Status | `--good`, `--warn`, `--serious`, `--bad` for marks and borders; `--good-text`, `--warn-text`, `--bad-text` for status words. States only, never series |
| Series | `--series-1` … `--series-6`. Chart colors in this order, never cycled |
| Type | `--sans`, `--serif`, `--mono`. Sizes `--t-xs` 12, `--t-sm` 13, `--t-md` 15, `--t-lg` 20, `--t-xl` 32, `--t-2xl` 48 |
| Space | `--s-1` 4 … `--s-8` 72 (4, 8, 12, 16, 24, 32, 48, 72) |
| Shape | `--radius` 10, `--radius-sm` 6, `--shadow` |

## Layout

```html
<main class="page stack loose">          <!-- centered column, 1120px; add .narrow for 720px -->
  <div class="row between">…</div>       <!-- horizontal, wraps; .between spreads it -->
  <div class="grid" style="--cols: 3">…</div>   <!-- equal columns, one column on narrow views -->
  <div class="stack tight">…</div>       <!-- vertical; .tight 8px, default 16px, .loose 32px -->
</main>
```

`.grow` lets a row child take the remaining room. Set `--gap` on `.stack`, `.row` or
`.grid` for any other gap.

## Text

`h1` (one per page), `h2`, `h3`; `.display` for one large serif statement; `.lead` for the
sentence under the title; `.muted`, `.small`, `.label` (small caps, sparingly); `.num` for
tabular numbers; `code`.

## Parts

| Class | Use |
|---|---|
| `.panel` (`.flush` for no padding, `.raised` for a shadow) | one unit of content |
| `.callout` (`.good`, `.warn`, `.bad`) | the takeaway, a warning, a recommendation |
| `.btn` (`.primary`, `.ghost`), `.input` | controls in mockups; one `.primary` per screen |
| `.badge` (`.good`, `.warn`, `.bad`) with `<span class="dot"></span>` | status with a word, never color alone |
| `.avatar`, `.tabs` (child `.on`), `.sidebar` (child `.on`) | mockup furniture |
| `.table` (cells `.num` align right) | rows of facts |
| `.stat` with `.value` and `.delta.up` or `.delta.down` | a headline number |
| `.window` (`.bar`, `.body`), `.phone` (`.screen`) | device frames for mockups |
| `.step-num` | a numbered step marker |
| `.chart`, `.legend` | see charts.md |
| `.board`, `.node`, `.edges` | see diagrams.md |

## Example

```html
<section class="panel stack">
  <div class="row between">
    <h2>Failed payments</h2>
    <span class="badge bad"><span class="dot"></span>3 need action</span>
  </div>
  <table class="table">
    <thead><tr><th>Customer</th><th>Reason</th><th class="num">Amount</th></tr></thead>
    <tbody><tr><td>Acme Ltd</td><td class="muted">Card expired</td><td class="num">$1,200</td></tr></tbody>
  </table>
</section>
```

## When you need more

Add a `<style>` block in the page and build from tokens:
`border: 1px solid var(--border); padding: var(--s-4); color: var(--muted)`. Need a
different font or a palette of your own? Set `[visuals] kit = "off"` (the user decides
that). New visuals then carry their own copy of the kit to change freely.
