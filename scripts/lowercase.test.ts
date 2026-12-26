import { expect, test } from "bun:test";
import { lowercase, rehypeLowercase } from "../docs/site/lib/lowercase";

test("lowercases words and keeps names", () => {
  expect(lowercase("Canopy runs on macOS. Canopy's PDFs, URLs and iOS panes")).toBe("canopy runs on macOS. canopy's PDFs, URLs and iOS panes");
  expect(lowercase("Ask Claude\nCode or Claude. Code stays on your Mac, in Xcode's simulator")).toBe("ask Claude\nCode or Claude. code stays on your Mac, in Xcode's simulator");
  expect(lowercase("A Machine is not a Mac. I")).toBe("a machine is not a Mac. i");
  expect(lowercase("Enter the pane, then press Enter. Dock a browser; see it in the Dock")).toBe("enter the pane, then press Enter. dock a browser; see it in the Dock");
});

test("keeps what a person has to match exactly", () => {
  const exact = "`Cmd+K` **Open in Canopy** https://github.com/Krishnapthm Ctrl+V";
  expect(lowercase(`Press ${exact}`)).toBe(`press ${exact}`);
  expect(lowercase("[The Canvas](canvas#Tile-View)")).toBe("[the canvas](canvas#Tile-View)");
});

test("the rehype step leaves code, keys, bold, ids and links alone", () => {
  const el = (tagName: string, value: string, properties = {}) => ({ type: "element", tagName, properties, children: [{ type: "text", value }] });
  const page = (heading: string, link: string, alt: string) => ({
    type: "root",
    children: [el("h2", heading, { id: "Your-Canvas" }), el("a", link, { href: "/Agents" }), el("code", "Canopy"), el("kbd", "K"), el("strong", "Save"), { type: "element", tagName: "img", properties: { alt } }],
  });
  const tree = page("Your Canvas", "Agents", "A Canopy canvas");
  rehypeLowercase()(tree);
  expect(tree).toEqual(page("your canvas", "agents", "a canopy canvas"));
});
