import { CodeBlock, Pre } from "fumadocs-ui/components/codeblock";
import Link from "next/link";
import { Children, cloneElement, isValidElement, type ComponentProps, type ReactElement, type ReactNode } from "react";
import { isFrame } from "@/lib/frames";
import { find } from "@/lib/shots";
import { text } from "@/lib/text";
import { isScene } from "@/scenes";
import { Frame } from "./frame";
import { Scene } from "./scene";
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
  const name = String(src).replace(/^(\.?\/)?shots\//, "");
  // A screenshot in public/shots wins, then the approved design, then a drawing.
  if (find(name) || find(`${name}-dark`)) return <Shot name={name} alt={alt} />;
  if (isFrame(name)) return <Frame name={name} alt={alt} />;
  return isScene(name) ? <Scene name={name} alt={alt} /> : <Shot name={name} alt={alt} />;
}

const CALLOUTS = {
  Note: <><circle cx="12" cy="12" r="9" /><path d="M12 7.5v5.500M12 16.300v.01" /></>,
  Tip: <><path d="M9.500 17.500h5M10.500 20.500h3" /><path d="M8.600 14.500a6 6 0 1 1 6.800 0c-.6.5-.9 1.100-.9 1.800h-5c0-.7-.3-1.300-.9-1.800z" /></>,
  Careful: <><path d="M12 4 2.800 19.500h18.400z" /><path d="M12 10v4.500M12 17v.01" /></>,
};

/** `> **Note:** ...`, `> **Tip:** ...` and `> **Careful:** ...` are callouts. Any other quote stays a plain box. */
function Quote({ children }: { children?: ReactNode }) {
  const [first, ...rest] = Children.toArray(children).filter((c) => isValidElement(c)) as ReactElement<{ children?: ReactNode }>[];
  const [lead, ...words] = Children.toArray(first?.props.children);
  const kind = isValidElement(lead) ? (Object.keys(CALLOUTS) as (keyof typeof CALLOUTS)[]).find((k) => text(lead) === `${k}:`) : undefined;
  if (!kind) return <blockquote>{children}</blockquote>;
  return <blockquote className={`callout ${kind.toLowerCase()}`}><svg viewBox="0 0 24 24" role="img" aria-label={kind}>{CALLOUTS[kind]}</svg><div>{cloneElement(first, {}, ...words)}{rest}</div></blockquote>;
}

export const components = {
  a: Anchor,
  code: Code,
  p: Paragraph,
  img: Image,
  blockquote: Quote,
  pre: ({ children, ref: _, ...props }: ComponentProps<"pre">) => <CodeBlock {...(props as ComponentProps<typeof CodeBlock>)}><Pre>{children}</Pre></CodeBlock>,
  table: (props: ComponentProps<"table">) => <div className={text(props.children).trimStart().startsWith("keydefault") ? "table settings" : "table"}><table {...props} /></div>,
};
