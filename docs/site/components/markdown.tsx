import { CodeBlock, Pre } from "fumadocs-ui/components/codeblock";
import Link from "next/link";
import type { ComponentProps, ReactNode } from "react";
import { text } from "@/lib/text";
import { Shot } from "./shot";

// A backticked shortcut (`Cmd+Shift+O`) is drawn as key caps, with the symbols a Mac prints on them.
const CAPS: Record<string, string> = { Cmd: "⌘", Shift: "⇧", Option: "⌥", Alt: "⌥", Ctrl: "⌃", Enter: "↩", Return: "↩", Backspace: "⌫", Delete: "⌫", Tab: "⇥", Esc: "esc", Escape: "esc", Space: "space", Up: "↑", Down: "↓", Left: "←", Right: "→" };
const KEY = String.raw`(?:${Object.keys(CAPS).join("|")}|F\d{1,2}|[A-Za-z0-9]|[\[\]\\/.,;'=?-])`;
const SHORTCUT = new RegExp(`^(?:(?:Cmd|Shift|Option|Alt|Ctrl)\\+)*${KEY}$`);

export function Code({ children, ...rest }: ComponentProps<"code">) {
  if (typeof children !== "string" || !SHORTCUT.test(children)) return <code {...rest}>{children}</code>;
  return <kbd title={children}>{children.split("+").map((k, i) => <span key={i}>{CAPS[k] ?? k}</span>)}</kbd>;
}

function Anchor({ href = "", children }: { href?: string; children?: ReactNode }) {
  if (/^(https?:|mailto:|#)/.test(href)) return <a className="link" href={href}>{children}</a>;
  const [slug, hash] = href.split("#");
  return <Link className="link" href={`/${slug === "index" ? "" : slug}${hash ? `#${hash}` : ""}`}>{children}</Link>;
}

/** A picture stands alone, so Markdown's paragraph around it goes. */
function Paragraph({ children }: { children?: ReactNode }) {
  const only = children as { type?: unknown; props?: { src?: string } } | undefined;
  return only?.type === Image ? <>{children}</> : <p>{children}</p>;
}
function Image({ src, alt = "" }: ComponentProps<"img">) {
  return <Shot name={String(src).replace(/^(\.?\/)?shots\//, "")} alt={alt} />;
}

export const components = {
  a: Anchor,
  code: Code,
  p: Paragraph,
  img: Image,
  pre: ({ children, ref: _, ...props }: ComponentProps<"pre">) => <CodeBlock {...(props as ComponentProps<typeof CodeBlock>)}><Pre>{children}</Pre></CodeBlock>,
  table: (props: ComponentProps<"table">) => <div className={text(props.children).trimStart().startsWith("KeyDefault") ? "table settings" : "table"}><table {...props} /></div>,
};
