# Docs pictures

`scenes.json` says what each picture shows. The app's own renderer draws them, with no core and no agent:

```sh
CANOPY_PICTURES=/tmp/pictures cargo test --locked docs_pictures -- --ignored
```

Add `CANOPY_SHOT=<name>` for one. The file pictures (`comment`, `files-panel`) need
`CANOPY_PICTURES_HOME=<empty folder>`, or their breadcrumbs show the temp folder. Do not share that
folder between scenes: files one scene writes show up in the next.
Each scene comes out in the light and the dark theme, as `<name>.png` and `<name>-dark.png`.
Put the results in `docs/site/public/shots/` under the same names (`cwebp -q 75`). A real screenshot may replace any of
them: keep the name, use png, jpg or webp, and delete the old file.

`docs-home.png` and `docs-page.png` are this site on a phone-sized screen; the scenes attach them.
