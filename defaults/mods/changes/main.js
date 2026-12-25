// The Changes pane is drawn by the app (src/window/canvas_view/changes_view.rs), which reads the
// repository with git; this mod gives the pane its name, icon and size (mod.json).
import { View, div } from "gpui-kit";

export default class Changes extends View {
  render() {
    return div();
  }
}
