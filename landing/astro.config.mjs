// The landing site builds to plain HTML and CSS in dist/, with no JavaScript.
import { fileURLToPath } from "node:url";
import { defineConfig } from "astro/config";

// The tokens, fonts and logo come from the app in crates/werdy-app/assets.
const repoRoot = fileURLToPath(new URL("..", import.meta.url));

export default defineConfig({
  site: "https://werdy-app.vercel.app",
  output: "static",
  trailingSlash: "always",
  build: {
    format: "directory",
    // Linked stylesheets only, so the Content Security Policy in vercel.json
    // can forbid inline styles.
    inlineStylesheets: "never",
  },
  devToolbar: { enabled: false },
  vite: {
    // Emit the icons as files: iOS does not read a home screen icon from a
    // data URL.
    build: { assetsInlineLimit: 0 },
    server: { fs: { allow: [repoRoot] } },
  },
});
