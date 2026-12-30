// Tiling a file pane makes it fill the canvas; leaving tile view puts it back where it was.
const bounds = () => {
    const panes = look({role: "group", label: "sample.md"}).nodes;
    if (panes.length !== 1) throw new Error(`${panes.length} panes called sample.md`);
    return JSON.stringify(panes[0].bounds);
};
const pane = open({kind: "file", path: "tests/ui/sample.md"}).pane;
const placed = bounds();
step("canvas.tile");
if (bounds() === placed) throw new Error(`tiling did not move the pane from ${placed}`);
step("canvas.tile");
if (bounds() !== placed) throw new Error(`leaving tile view left the pane at ${bounds()}, not ${placed}`);
close({pane});
