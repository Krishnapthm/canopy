# Visuals

A visual is a page an agent draws for you: a screen mockup, an architecture diagram, a chart,
a comparison or a step-by-step explainer. It opens in a pane beside the agent, you point at
the part you want changed, and the agent edits it. Canopy keeps every version, so you can say
"go back to v2" or "like v3, but with the sidebar on the right". Visuals stay on your machine.
Nothing about them is uploaded or shared, and the page itself cannot reach the network.

Ask for one in plain words:

```text
Mock up the billing settings screen we just discussed, with the failed-payment state.
Draw how a checkout request moves through web, orders-api and the fulfilment queue.
Chart signups per month from data/signups.csv and tell me what changed in March.
```

Agents learn how from the `canopy-visuals` skill, which Canopy installs next to the `canopy`
skill (see [Agent Setup](Agent-Setup)).

## What the agent does

The agent starts from one of six starters, fills it with real content and checks it:

```sh
canopy visual new checkout-flow --from flow
# checkout-flow: /work/shop/.canopy/visuals/checkout-flow/index.html (v1, from flow), open in p7, wired to you.
# Fill every [[slot]], then run canopy visual check checkout-flow
canopy visual check checkout-flow
# 1. 3 unfilled slots left, first [[External system]]: replace every [[...]] with real content
# 2. div.node "orders-api" spills 38px past its box
```

| Starter | For |
|---|---|
| `screen` | A page or app screen in a browser window frame, or a phone frame. |
| `flow` | Architecture, data flow or a process: boxes on a grid, with arrows drawn from `data-to`. |
| `chart` | A bar or line chart drawn from a small JSON block, with headline numbers. |
| `compare` | Options against criteria, ending in a recommendation. |
| `explainer` | How something works, in clickable steps. |
| `blank` | Anything else. |

`canopy visual check` reads the file and the rendered page. From the file it reports unfilled
`[[slots]]`, placeholder text, anything loaded from the network, a missing title, more than
one `<h1>`, emoji used as icons, and font or color overrides that skip the kit. From the page
it reports sideways scrolling, text spilling out of its box or overlapping other text, text
under 11 px, contrast under 3:1, images that did not load, and script errors. It exits 1 while
problems remain, so the agent fixes them before it tells you the visual is ready.

## Point at what to change

A visual pane is a [browser pane](Browser-Pane) showing the page, so everything there works
here: click the page to use it, and use **Annotate** to select an element or region and
type a note. The agent receives the page path, the element and your note, plus a marked-up
screenshot:

```text
@file:///work/shop/.canopy/visuals/checkout-flow/v3.html #api
Split this into orders-api and payments-api.
```

The file name says which version you were looking at. Agents make the change in the latest.

To edit the page yourself, switch the pane to **Source** in its helper bar.

## Versions

Canopy saves the page as a new version each time an agent's turn ends and the page changed,
so one request makes one version, however many edits the agent made. It also saves one when
the visual is made and before a restore.

Click **Versions** in the pane's helper bar (or open its **⋯** menu) to see **Latest** and the
12 newest versions, with how long ago each was saved. Choose one to show it in the same pane.
While an older version shows, the menu also has:

- **Restore v*N***: makes it the latest again. The page you had is saved as a version first,
  and the restored one becomes the newest, so history only grows.
- **Open v*N* beside**: opens it in a pane of its own, to compare with the latest.

Agents use the same history from the terminal:

```sh
canopy visual ls                      # every visual here: name, newest version, last change, title
canopy visual ls checkout-flow        # its versions, newest first, with their paths
canopy visual restore checkout-flow v2
```

## Where visuals live

Each visual is a folder in your project, so agents can write it with their normal file tools,
even sandboxed ones:

```text
<project>/.canopy/visuals/
  kit.css             the shared style kit, written by Canopy
  .gitignore          keeps visuals out of git (see visuals.gitignore)
  checkout-flow/
    index.html        the latest, the file agents edit
    v1.html v2.html   saved versions
```

`canopy visual new` puts the folder in the nearest folder that already has `.canopy/visuals`,
else at the root of the git checkout, else in the current folder. Delete a visual by deleting
its folder.

The kit gives every page the same tokens (colors that work in light and dark, a type scale,
spacing) and a few parts (panels, buttons, tables, stats, diagram nodes, device frames).
Canopy rewrites `kit.css` when an agent runs `canopy visual new` or `check`, so change a
page's look in the page itself.

## Settings

In `config.toml` (see [Config Reference](Config-Reference)):

```toml
[visuals]
version_on = "turn"   # or "save": a version on every saved change to an open visual
keep = 50             # versions kept per visual; 0 keeps all
gitignore = true      # canopy visual new writes .canopy/visuals/.gitignore
kit = "on"            # "off": new pages carry their own copy of the kit, free to change
```

## Limits and privacy

- A visual page runs its own scripts, so explainers and toggles work. It can read files
  under `.canopy/visuals/` and nothing else, and every network request it makes is blocked.
- Its **⋯** menu has no **Open in** and **Copy link**: visuals stay in Canopy.
- Visual panes show the page on macOS, where browser panes run. On Linux a visual opens as
  Source, rendered checks are skipped and versions work through `canopy visual ls` and
  `restore`.
- With `version_on = "save"`, Canopy sees saves only for visuals open in a pane.

## Troubleshooting

**The page shows no styles.** The page must link `../kit.css`, and the kit is written on
`canopy visual new` and `check`. Run `canopy visual check <name>` to rewrite it.

**`Rendered checks skipped: no pane shows it`.** Open the visual with
`canopy pane new file .canopy/visuals/<name>/index.html`, then check again.

**No new version after the agent's change.** Versions are saved when the agent's turn ends,
and only when the page changed. With `version_on = "save"`, the visual must be open in a pane.

## See also

- [Let Agents Show You](Let-Agents-Show-You): the other ways agents put things on the canvas.
- [Browser Pane](Browser-Pane): Annotate, Source and the pane's menu.
- [Comments](Comments): how notes reach an agent.
