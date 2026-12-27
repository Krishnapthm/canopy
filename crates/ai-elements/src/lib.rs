//! Canopy's component library: every part the app draws more than once, as native GPUI elements.
//! It began as the chat components of [AI Elements](https://elements.ai-sdk.dev) (shadcn/ui); the
//! sizes, colors, states and motion are now the ones of Canopy's own design.
//!
//! The crate knows nothing of Canopy. The app sets [`Tokens`] once per theme, draws the elements
//! with its own data and gets the person's actions through callbacks.
//!
//! - Lengths are CSS px at 100%, written `u(14.)`: rems, so a component follows the UI zoom in a
//!   dock and the pane's scale on the canvas. Never write `px()` for a component's own size.
//! - A component adapts to the width of the pane it is in, not the window: see [`Width`].
//! - Overlays (dialog, menu, hover card) draw inside the pane, which plays the part of the web
//!   page's viewport. They are plain absolute children, so they scale and clip with the pane.

mod attachments;
mod badge;
mod button;
mod checkpoint;
mod code_block;
mod collapsible;
mod command;
mod comment;
mod confirmation;
mod context;
mod conversation;
mod diff;
mod form;
mod icon;
mod inline;
mod label;
mod markdown;
mod menu;
mod message;
mod model_picker;
mod model_selector;
mod pane;
mod pane_list;
mod panel;
mod prompt_input;
mod reasoning;
mod rich_text;
mod scroll;
mod shimmer;
mod status;
mod suggestion;
pub mod surface;
mod tabs;
mod task;
mod text_field;
pub mod theme;
mod tool;
mod tooltip;
mod trace;

pub use attachments::{Attachment, AttachmentKind, Attachments, Preview, Previews};
pub use badge::Badge;
pub use tooltip::Tooltip;
pub use trace::{Activity, Question, Questions, StepState, Trace, TraceStep};
pub use button::{Button, ButtonSize, Variant};
pub use checkpoint::Checkpoint;
pub use code_block::{CodeBlock, Highlighter};
pub use comment::{COMMENT_WIDTH, CommentCard, SelectionBar};
pub use command::{Command, CommandEvent, CommandGroup, CommandItem, RowContent, command_score};
pub use confirmation::{APPROVE, Confirmation, ConfirmationState, REJECT};
pub use context::{ContextUsage, Costs, Usage};
pub use conversation::{Conversation, ConversationEmptyState, ConversationState};
pub use diff::{DiffColors, DiffHeader, DiffLine, DiffRow, DiffSide, FileDiff, LineKind, OnComment, change_row, changed_ranges, diff_body, diff_end, diff_gap, diff_line, diff_pair, diff_rows};
pub use form::{Card, ChoiceCard, Field, ListRow};
pub use icon::{Icon, Logo, Spinner};
pub use inline::Sentence;
pub use label::Label;
pub use menu::{Menu, MenuBadge, MenuEvent, MenuItem};
pub use message::{Message, MessageAction, MessageContent, MessageResponse, Role, markdown};
pub use model_picker::{ModelPicker, ModelPickerEvent};
pub use model_selector::{GroupNote, Model, ModelGroup, ModelSelector, ModelSelectorEvent, ModelTrigger};
pub use pane::{Cell, FadeIn, PORT, PORT_OUT, PaneFrame, PaneHeader, Tint, pane_action, wire_port};
pub use pane_list::{ChipNames, PaneCard, PaneChip, PaneList, PaneSwitcher};
pub use panel::{Panel, Resizer, Side, panel_transition};
pub use prompt_input::{Mic, MicState, PromptEvent, PromptInput, PromptStatus, mic_button};
pub use reasoning::Reasoning;
pub use scroll::{ScrollFade, edge_fades, reveal_focus};
pub use shimmer::Shimmer;
pub use status::{NumberBadge, Status, StatusDot};
pub use suggestion::{Suggestion, Suggestions};
pub use surface::{Elevation, OnSurface, PaneState, Surface, Surfaces, pane_glow};
pub use tabs::{Segments, Tab, TabStrip};
pub use task::{Task, TaskItem, TaskItemFile};
pub use text_field::{NameField, Renamed};
pub use theme::{REM, Tokens, Width, color_transition, css_transition, ring, shadow_lg, shadow_md, shadow_xs, u};
pub use tool::{Tool, ToolSection, ToolState};

/// What the interaction tests share: a window that draws one element, and real key presses.
#[cfg(test)]
pub(crate) mod testing {
    use gpui::{AnyElement, App, Context, IntoElement, KeyDownEvent, KeyUpEvent, Keystroke, Render, TestAppContext, VisualTestContext, Window};

    pub struct Harness(Box<dyn Fn(&mut Window, &mut App) -> AnyElement>);

    impl Render for Harness {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement { (self.0)(window, cx) }
    }

    pub fn open<E: IntoElement>(cx: &mut TestAppContext, f: impl Fn(&mut Window, &mut App) -> E + 'static) -> &mut VisualTestContext {
        cx.update(|cx| { gpui_base::init(cx); cx.set_reduce_motion(true); });
        let (_, cx) = cx.add_window_view(|_, _| Harness(Box::new(move |w, cx| f(w, cx).into_any_element())));
        draw(cx);
        cx
    }

    pub fn draw(cx: &mut VisualTestContext) {
        cx.run_until_parked();
        cx.update(|window, cx| { window.refresh(); window.draw(cx).clear(cx) });
    }

    /// Moves focus to the next tab stop, as Tab does in the app.
    pub fn tab(cx: &mut VisualTestContext) {
        cx.simulate_keystrokes("f19");
        cx.update(|window, cx| window.focus_next(cx));
        draw(cx);
    }

    pub fn press(cx: &mut VisualTestContext, key: &str) {
        let keystroke = Keystroke::parse(key).unwrap();
        cx.simulate_event(KeyDownEvent { keystroke: keystroke.clone(), is_held: false, prefer_character_input: false });
        cx.simulate_event(KeyUpEvent { keystroke });
        draw(cx);
    }
}
