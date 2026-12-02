import { execFileSync } from "node:child_process";
import { pathToFileURL } from "node:url";

function documentation(path) {
  // The Rust style tests compile these tokens into the test binary.
  if (path === "docs/design/tokens.md") return false;
  if (path === "README.md") return true;
  return path.startsWith("docs/") && (
    path.endsWith(".md") || /^docs\/readme\/[^/]+\.(png|svg)$/.test(path)
  );
}

export function needsAppChecks(cwd, base, head) {
  if (!base || /^0+$/.test(base)) return true;
  // Disable rename detection so moving a source file into docs includes its deletion.
  const names = execFileSync("git", ["diff", "--no-renames", "--name-only", "-z", base, head, "--"], {
    cwd, encoding: "utf8",
  });
  return names.split("\0").some((path) => path && !documentation(path));
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  console.log(needsAppChecks(process.cwd(), process.argv[2], "HEAD"));
}
