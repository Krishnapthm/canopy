// The theme is picked by pressing its card in settings, and the card then shows it is on.
const card = label => {
    const found = look({role: "list_box_option", label}).nodes;
    if (found.length !== 1) throw new Error(`${found.length} theme cards called ${label}`);
    return found[0];
};
const pick = label => {
    press_ui({role: "list_box_option", label});
    if (!card(label).selected) throw new Error(`${label} is not on after pressing it`);
};
step("app.settings", {section: "look"});
pick("graphite");
pick("Canopy Dark");
step("overlay.close");
if (look({role: "list_box_option", label: "Canopy Dark"}).nodes.length) throw new Error("settings did not close");
