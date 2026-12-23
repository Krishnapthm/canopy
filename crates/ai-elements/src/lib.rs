//! The chat components of [AI Elements](https://elements.ai-sdk.dev) (shadcn/ui, new-york style)
//! as native GPUI elements: same sizes, colors, states and motion as the React originals.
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
mod button;
mod code_block;
mod command;
mod conversation;
mod icon;
mod markdown;
mod menu;
mod message;
mod model_selector;
mod prompt_input;
mod rich_text;
mod shimmer;
pub mod theme;
mod tooltip;

pub use attachments::{Attachment, AttachmentKind, Attachments};
pub use button::{Button, ButtonSize, Variant};
pub use code_block::{CodeBlock, Highlighter};
pub use command::{Command, CommandEvent, CommandGroup, CommandItem, RowContent, command_score};
pub use conversation::{Conversation, ConversationEmptyState, ConversationState};
pub use icon::{Icon, Logo, Spinner};
pub use menu::{Menu, MenuEvent, MenuItem};
pub use message::{Message, MessageAction, MessageActions, MessageContent, MessageResponse, Role, markdown};
pub use model_selector::{GroupNote, Model, ModelGroup, ModelSelector, ModelSelectorEvent, ModelTrigger};
pub use prompt_input::{PromptEvent, PromptInput, PromptStatus};
pub use shimmer::Shimmer;
pub use theme::{Tokens, Width, color_transition, css_transition, ring, shadow_lg, shadow_md, shadow_xs, u};
