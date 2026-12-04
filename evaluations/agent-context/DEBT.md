# Ponytail debt

26 existing first-party shortcut markers. This audit adds none.

| Area | Limit and upgrade trigger |
|---|---|
| Release workflow | Releases build cold because tags cannot save the normal cache. No trigger specified. |
| Files search | Relative substring matching. Add ranking when result lists get noisy. |
| Toast mod | Length estimates truncation. Use native measurements when GPUI exposes them. |
| Toolbar | Local spaces only. Remote edits need remote file writes. |
| Dev launcher | A second launch is not detected. Close the first window before launching again. No automatic upgrade specified. |
| Core lookup | Login path recovery is Unix-only. Windows relies on the installer path. No trigger specified. |
| Program usage | Claude and Codex transcript formats only. Add other installed agents after verification. |
| Program flags | Local zsh and fish only. Add bash or Windows when startup integration needs them. |
| Sub-agent records | Claude Code transcript shape only. Extend when another agent's sub-agents get pills. |
| Plan selection | Repeated rendered lines can select the wrong source line. Use offsets when the text view exposes them. |
| Annotate raster | No text burned into the image. Add font rendering if labels need it. |
| Annotate pop-out | Live view can cover the bar while Space is held. Mask the view if needed. |
| Browser menu | Live page hides under the menu. Use the canvas mask if the tradeoff is visible. |
| Browser snapshots | Decode on the main thread. Move decoding if many tabs make loading slow. |
| Browser favicon | Uses a globe to avoid an extra request. No trigger specified. |
| Browser pinch | WebKitGTK pinch unverified. Check it in the Linux sandbox. |
| Browser memory | Hidden native views stay alive. Release them on rest if memory matters. |
| Browser resize | A snapshot may predate relayout. It refreshes after the next load. No trigger specified. |
| Browser clear | No completion callback. Wait when the native API exposes one. |
| CEF input | Printable keys only. Add IME and physical keys for parity. |
| Native overlay bounds | Tooltip cover bounds are unavailable. Measure if tooltips need to overlap a live page. |
| Native overlay corners | Rectangular masks leave square corners. Use pane-shaped masks if needed. |
| PDF sizing | Parsing runs on the canvas thread. Move it if large PDFs stall the view. |
| Simulator bezel | Theme changes keep the old corner fill until reopening. No trigger specified. |
| Wire agent detection | Detects by launch program. Use a core fact if the core supplies one. |
| Wire files | One unswept file per terminal ID. Delete on terminal end if they pile up. |
