// The site shows its words in lowercase, except names. Done while building, not with CSS, which would turn macOS
// into macos. The Markdown at /md and in llms.txt stays as written.

/** Names with one capital, which look like the start of a sentence. A name with a capital further in (macOS, PDFs, GitHub) is kept without being listed. */
const NAMES = [
  // Longer names first, so "Claude Code" is found before "Claude".
  "Claude Code", "Anthropic Messages", "Web Inspector", "Device Hub", "Discussions", "Developer ID", "MacBook Air", "Core Audio", "Speech framework", "macOS Preview",
  "3D", "Amp", "Android", "Anthropic", "Apple", "Bun", "Chrome", "Chromium", "Claude", "Codex", "Copilot", "Cursor", "Electron", "Fable", "Finder", "Firefox", "Fridays",
  "Gemini", "Ghostty", "Git", "Japanese", "Keychain", "Linux", "Mac", "Markdown", "Mondays", "Ollama", "Pi", "Rust", "Safari", "Swift", "Ubuntu", "Windows", "Xcode", "Zed", "Zig",
  // Words that are a name or a key only in some places.
  "the Dock", "Dock tile", "Escape", "Esc", "press Enter", "until Enter", "Space held", "Option key", "macOS Option",
];

// Kept as they are: `code`, **bold**, link targets, addresses, shortcuts and names. A name may break across lines.
const KEPT = ["`[^`]*`", String.raw`\*\*.+?\*\*`, String.raw`\]\([^)]*\)`, String.raw`https?:\/\/\S+`, String.raw`\b(?:Cmd|Ctrl|Shift|Option|Alt)\+\S+`, ...NAMES.map((n) => `\\b${n.replaceAll(" ", "\\s+")}\\b`)];
const WORDS = new RegExp(`(${KEPT.join("|")})|\\p{L}[\\p{L}\\p{N}_]*`, "gsu");

/** Text or Markdown in the site's casing. */
export const lowercase = (text: string) => text.replace(WORDS, (word, kept) => (kept || /^.+\p{Lu}/u.test(word) ? word : word.toLowerCase()));

type Node = { type: string; tagName?: string; value?: string; properties?: Record<string, unknown>; children?: Node[] };
const EXACT = new Set(["pre", "code", "kbd", "strong"]);

/** The rehype step: every text of a page but code, keys and the names of buttons, which are bold. */
export const rehypeLowercase = () => function walk(node: Node) {
  if (EXACT.has(node.tagName ?? "")) return;
  if (node.type === "text") node.value = lowercase(node.value!);
  if (typeof node.properties?.alt === "string") node.properties.alt = lowercase(node.properties.alt);
  node.children?.forEach(walk);
};
