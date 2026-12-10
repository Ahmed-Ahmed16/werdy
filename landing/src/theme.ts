// The browser bar colour (`theme-color`) must be a literal in the HTML, so it
// is read at build time from the app's tokens.css instead of being copied.
import tokens from "../../crates/werdy-app/assets/tokens.css?raw";

function background(selector: string): string {
  const start = tokens.indexOf(selector);
  const match = start < 0 ? null : /--bg:\s*(#[0-9A-Fa-f]{3,8})\s*;/.exec(tokens.slice(start));
  if (!match) {
    throw new Error(`tokens.css has no --bg colour after ${selector}`);
  }
  return match[1];
}

export const themeColor = {
  light: background('[data-theme="light"]'),
  dark: background('[data-theme="dark"]'),
};
