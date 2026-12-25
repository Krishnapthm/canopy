/** The words of a heading, whatever markup it holds. */
export function text(node: unknown): string {
  if (node == null || typeof node === "boolean") return "";
  if (Array.isArray(node)) return node.map(text).join("");
  if (typeof node === "object") return text((node as { props?: { children?: unknown } }).props?.children);
  return String(node);
}
