// A note opens, the user can find it, and closing it takes it away.
const notes = () => look({role: "group", label: "Note"}).nodes;
if (notes().length) throw new Error("a note is already open");
const note = open({kind: "mod:note"});
if (notes().length !== 1) throw new Error("the note is not on the canvas");
close({pane: note.pane});
if (notes().length) throw new Error("the note is still there");
