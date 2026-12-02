import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { mkdtempSync, mkdirSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import test from "node:test";
import { needsAppChecks } from "../ci-scope.mjs";

test("CI compares both sides of a rename and the whole pushed range", () => {
  const cwd = mkdtempSync(join(tmpdir(), "werdy-ci-scope-"));
  const git = (...args) => execFileSync("git", args, { cwd, encoding: "utf8" }).trim();
  const commit = () => {
    git("add", "-A");
    git("commit", "-qm", "test");
    return git("rev-parse", "HEAD");
  };
  git("init", "-q");
  git("config", "user.email", "ci@example.invalid");
  git("config", "user.name", "CI test");
  writeFileSync(join(cwd, "README.md"), "original");
  writeFileSync(join(cwd, "code.rs"), "runtime");
  const base = commit();

  writeFileSync(join(cwd, "README.md"), "updated");
  mkdirSync(join(cwd, "docs/readme"), { recursive: true });
  writeFileSync(join(cwd, "docs/readme/screen.png"), "image");
  const docs = commit();
  assert.equal(needsAppChecks(cwd, base, docs), false);

  git("mv", "code.rs", "docs/moved.md");
  const rename = commit();
  assert.equal(needsAppChecks(cwd, docs, rename), true);

  writeFileSync(join(cwd, "README.md"), "updated again");
  const finalDocs = commit();
  assert.equal(needsAppChecks(cwd, rename, finalDocs), false);
  assert.equal(needsAppChecks(cwd, docs, finalDocs), true);

  mkdirSync(join(cwd, "docs/design"), { recursive: true });
  writeFileSync(join(cwd, "docs/design/tokens.md"), "tokens");
  assert.equal(needsAppChecks(cwd, finalDocs, commit()), true);
  assert.equal(needsAppChecks(cwd, "0".repeat(40), "HEAD"), true);
});
