# Charts

A chart is read by people and drawn by you. Work through these steps in order. Color comes last.

## 1. Is it a chart?

| The data's job | Form |
|---|---|
| One number that matters | a `.stat` with its delta, no chart |
| Compare categories | bar chart (`"type": "bar"`), sorted unless the order means something |
| Change over time | line chart (`"type": "line"`), time on the x-axis |
| Parts of a whole, 2 to 5 parts | bars, or a single stacked row of labelled `.stat`s |
| Exact values to look up | a `.table`, not a chart |

No pie with more than 3 slices, no 3D, no dual y-axes. Two measures with different units
make two charts.

## 2. The chart starter

Edit only the JSON in `<script id="data">`:

```json
{
  "type": "line",
  "unit": "signups",
  "labels": ["Jan", "Feb", "Mar", "Apr"],
  "series": [
    { "name": "Organic", "values": [120, 180, 160, 240] },
    { "name": "Paid", "values": [90, 110, 150, 170] }
  ]
}
```

The script draws one y-axis from zero with 4 gridlines, and colors series in kit order. Bars
get a legend. Lines are named at their ends instead. Every mark has a hover title with its
exact value. At most 6 series: fold the rest into "Other" or make small multiples (one chart
per series in a `.grid`).

## 3. Words

- The `<h1>` states the finding ("Paid signups flattened in March"), not the topic ("Signups").
- The lead names what was measured, the period and the source.
- Text uses ink tokens (`--text`, `--muted`), never a series color.
- Plot only data you have. Simulated or illustrative numbers say so in the subtitle, on the
  page itself, not only in chat.

## 4. Color

- Categories: `--series-1` … `--series-6` in order. A series keeps its color when filters
  change the set.
- One measure across ordered steps (a heat scale): one hue, light to dark (`--series-1` at
  rising opacity).
- Good or bad states: `--good`, `--warn`, `--bad`, always with a word or icon.

## Your own SVG

If the starter cannot draw it (a scatter, a timeline), write inline SVG with
`class="chart"` and `viewBox`. Use `.grid-line`, `.axis`, `.tick` and
`.series-label` for chrome, `style="fill: var(--series-1)"` for marks, a `<title>` in each
mark for hover, 2px lines, and at least 8px markers. Run `canopy visual check` after.
