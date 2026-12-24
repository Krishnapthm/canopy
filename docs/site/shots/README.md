# Docs pictures

`scenes.json` says what each picture shows. The app's own renderer draws them, with no core and no agent:

```sh
CANOPY_PICTURES=/tmp/pictures cargo test --locked docs_pictures -- --ignored
```

Add `CANOPY_SHOT=<name>` for one, and `CANOPY_PICTURES_HOME=/Users/sam` for short paths in pane headers.
Each scene comes out in the light and the dark theme, as `<name>.png` and `<name>-dark.png`.
Put the results in `docs/site/public/shots/` under the same names. A real screenshot may replace any of
them: keep the name, use png, jpg or webp, and delete the old file.
