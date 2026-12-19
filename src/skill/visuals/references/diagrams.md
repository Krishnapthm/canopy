# Diagrams

A diagram earns its place when it shows the real mechanism: what calls what, where data goes,
what happens in which order. Draw the actual parts of the system you are discussing, named as
the code names them, not a generic "Frontend, Backend, Database".

## The board

The `flow` starter puts `.node` boxes on a grid and draws arrows between them:

```html
<div class="board" style="--cols: 3">
  <svg class="edges" aria-hidden="true"></svg>
  <div class="node" id="web" data-to="api: POST /orders" style="grid-column: 1; grid-row: 1">
    <b>web</b><small>Next.js checkout</small>
  </div>
  <div class="node accent" id="api" data-to="queue, db" style="grid-column: 2; grid-row: 1">
    <b>orders-api</b><small>validates, reserves stock</small>
  </div>
  <div class="node store" id="db" style="grid-column: 2; grid-row: 2"><b>Postgres</b><small>orders</small></div>
  <div class="node" id="queue" style="grid-column: 3; grid-row: 1"><b>fulfilment queue</b></div>
</div>
```

- `--cols` sets the columns. `grid-column` and `grid-row` place a node. Empty cells are fine.
- `data-to="a, b: label"` draws an arrow to each id, with an optional label after a colon.
  Every id must exist: `canopy visual check` reports a missing one as a script error.
- The script picks the side facing the target and redraws on resize. Edit nodes and
  `data-to`, never the script.
- `--row-gap` and `--col-gap` on `.board` space it out when labels crowd.

## Node kinds

| Class | Means |
|---|---|
| `.node` | a component, service, step |
| `.node.accent` | the one part this diagram is about (one per diagram) |
| `.node.store` | data at rest: a database, bucket, cache |
| `.node.ghost` | outside our system, or planned but not built |

`<b>` is the name, `<small>` one line on what it does. Keep a node to those two lines.

## Shapes of diagram

- **Architecture or data flow:** left to right, source to sink. Stores below what writes them.
- **Process:** one row or column of steps. Put decisions on their own row, labelled branches.
- **Sequence (who calls whom, in order):** a column per participant (row 1), then numbered
  steps as rows (`<b>1. POST /pay</b>`), each a node in the caller's column with `data-to` to
  the callee's node in the same row.
- **Before and after:** two boards in a `.grid` with `--cols: 2`, the changed node `.accent`.

## Keep it readable

- At most about 12 nodes. More means two diagrams, or a higher-level one.
- Labels short enough to stay on one line at the board's width. `canopy visual check` reports
  overflow and overlap.
- Put the non-obvious part in a `.callout` below the board, in a sentence or two.
