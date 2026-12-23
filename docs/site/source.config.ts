import { defineConfig } from "fumadocs-mdx/config";

export default defineConfig({
  mdxOptions: {
    // Pictures are names (`shots/wire`), not files: components/shot.tsx resolves them.
    remarkImageOptions: false,
    rehypeCodeOptions: { themes: { light: "min-light", dark: "min-light" }, defaultColor: "light" },
  },
});
