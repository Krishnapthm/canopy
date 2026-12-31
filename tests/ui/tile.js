// Tiling a file pane makes it fill the canvas; leaving tile view gives it its own size back,
// where the grid was.
const bounds = () => {
    const panes = look({role: "group", label: "sample.md"}).nodes;
    if (panes.length !== 1) throw new Error(`${panes.length} panes called sample.md`);
    return JSON.stringify(panes[0].bounds);
};
const pane = open({kind: "file", path: "tests/ui/sample.md"}).pane;
const size = () => JSON.stringify(JSON.parse(bounds()).slice(2));
const placed = bounds(), own = size();
step("canvas.tile");
if (bounds() === placed) throw new Error(`tiling did not move the pane from ${placed}`);
step("canvas.tile");
if (size() !== own) throw new Error(`leaving tile view left the pane sized ${size()}, not ${own}`);
close({pane});
