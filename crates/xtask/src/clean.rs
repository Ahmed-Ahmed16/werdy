//! `clean merged`: remove worktrees and branches whose work is already merged.
//!
//! The choice of what is safe to remove is made by `plan`, a pure function
//! over facts read from git and gh. The rest of this file only reads those
//! facts and carries out the plan.

use std::collections::HashSet;

use serde_json::Value;

use crate::disk::{self, format_size};
use crate::process::{capture, capture_ok};

/// The folder, under the main checkout, where agent worktrees live.
pub const WORKTREES_DIR: &str = ".claude/worktrees";
const MAIN: &str = "main";
const REMOTE: &str = "origin";
const BASE: &str = "origin/main";
/// The most pull requests read from gh. Reaching it means the list may be
/// cut off, so the command stops instead of missing an open pull request.
const PR_LIMIT: usize = 1000;
/// Ignored folders that only hold build output a build makes again.
/// Any other ignored file (`.env`, a keystore, `.android-signing/`, the
/// signed release build folder) keeps the worktree.
const BUILD_OUTPUT_DIRS: &[&str] = &["target", "target-android", "node_modules"];
const BUILD_OUTPUT_PATHS: &[&str] = &["supabase/functions/flag-scan/generated/"];
/// Status options that list every untracked file whatever the user's git
/// config says, and ignored paths with one line per ignored folder.
const STATUS_ARGS: &[&str] = &[
    "-c",
    "status.showUntrackedFiles=all",
    "status",
    "--porcelain",
    "--untracked-files=all",
    "--ignored=matching",
];

/// One entry of `git worktree list --porcelain`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Worktree {
    pub path: String,
    pub head: String,
    /// The branch name without `refs/heads/`; `None` when detached.
    pub branch: Option<String>,
    pub locked: bool,
    /// The folder is gone; `git worktree prune` drops the entry.
    pub prunable: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrState {
    Open,
    Merged,
    Closed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PullRequest {
    pub branch: String,
    pub state: PrState,
    pub head: String,
    /// The branch the pull request merges into.
    pub base: String,
    /// The head branch lives in a fork, not in this repository.
    pub from_fork: bool,
}

/// What `git status` says about a worktree.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cleanliness {
    Clean,
    /// Uncommitted or untracked changes.
    Changes,
    /// Ignored files outside build output, such as `.env` or a keystore.
    IgnoredFiles,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorktreeFacts {
    pub worktree: Worktree,
    pub cleanliness: Cleanliness,
    /// HEAD is already part of `origin/main`.
    pub head_in_main: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Branch {
    /// For a remote branch, the name without `origin/`.
    pub name: String,
    pub tip: String,
    /// The tip is already part of `origin/main`.
    pub in_main: bool,
}

/// Everything `plan` needs to know. Gathered by `gather` in real runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Facts {
    /// The first worktree git lists, the main checkout.
    pub main_path: String,
    /// The checkout this command runs in.
    pub current_path: String,
    pub worktrees: Vec<WorktreeFacts>,
    pub local_branches: Vec<Branch>,
    pub remote_branches: Vec<Branch>,
    pub pulls: Vec<PullRequest>,
}

/// Why a worktree stays.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Keep {
    MainCheckout,
    CurrentFolder,
    OutsideWorktreesDir,
    Locked,
    Uncommitted,
    IgnoredFiles,
    Detached,
    OpenPullRequest,
    NoPullRequest,
    NewCommits,
}

impl Keep {
    pub fn reason(self) -> &'static str {
        match self {
            Keep::MainCheckout => "main checkout",
            Keep::CurrentFolder => "this command runs here",
            Keep::OutsideWorktreesDir => "not under .claude/worktrees",
            Keep::Locked => "locked",
            Keep::Uncommitted => "uncommitted or untracked changes",
            Keep::IgnoredFiles => {
                "ignored files that are not build output, such as .env or a keystore"
            }
            Keep::Detached => "detached HEAD, no branch",
            Keep::OpenPullRequest => "pull request still open",
            Keep::NoPullRequest => "no pull request yet, may be a new session",
            Keep::NewCommits => "commits that are not in main or the pull request",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Removal {
    pub path: String,
    pub branch: String,
    /// HEAD when the plan was made; a worktree that moved since is left alone.
    pub head: String,
    pub state: PrState,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Plan {
    pub remove_worktrees: Vec<Removal>,
    pub keep_worktrees: Vec<(String, Keep)>,
    /// Entries whose folder is already gone.
    pub prune: Vec<String>,
    /// With the tip that was checked; a branch that moved since stays.
    pub delete_local: Vec<Branch>,
    /// Names without `origin/`, with the tip that was checked.
    pub delete_remote: Vec<Branch>,
}

/// Paths from git use forward slashes; Windows paths are not case sensitive.
/// Treating two paths as equal by mistake only keeps more, never removes more.
pub fn normalize_path(path: &str) -> String {
    path.replace('\\', "/")
        .trim_end_matches('/')
        .to_ascii_lowercase()
}

fn under_worktrees_dir(path: &str, main_path: &str) -> bool {
    let prefix = format!("{}/{WORKTREES_DIR}/", normalize_path(main_path));
    normalize_path(path).starts_with(&prefix)
}

fn pulls_for<'a>(
    pulls: &'a [PullRequest],
    branch: &'a str,
) -> impl Iterator<Item = &'a PullRequest> {
    pulls.iter().filter(move |pull| pull.branch == branch)
}

/// An open pull request from this branch, or one that merges into it.
/// Pull requests from forks count too: keeping more is always safe.
fn in_open_pull(pulls: &[PullRequest], branch: &str) -> bool {
    pulls
        .iter()
        .any(|pull| pull.state == PrState::Open && (pull.branch == branch || pull.base == branch))
}

/// A merged or closed pull request whose head is exactly this commit. Only
/// pull requests from this repository count: a fork may reuse a branch name.
fn finished_pull_at<'a>(
    pulls: &'a [PullRequest],
    branch: &str,
    tip: &str,
) -> Option<&'a PullRequest> {
    pulls.iter().find(|pull| {
        !pull.from_fork && pull.branch == branch && pull.state != PrState::Open && pull.head == tip
    })
}

fn is_build_output(path: &str) -> bool {
    BUILD_OUTPUT_PATHS
        .iter()
        .any(|prefix| path.starts_with(prefix))
        || path
            .trim_end_matches('/')
            .split('/')
            .any(|part| BUILD_OUTPUT_DIRS.contains(&part))
}

/// Reads `git status --porcelain --ignored=matching`. Any change or untracked
/// file means `Changes`. An ignored path (`!!`) outside build output means
/// `IgnoredFiles`, because `git worktree remove` deletes ignored files too.
pub fn classify_status(porcelain: &str) -> Cleanliness {
    let mut result = Cleanliness::Clean;
    for line in porcelain.lines().filter(|line| !line.trim().is_empty()) {
        match line.strip_prefix("!! ") {
            Some(path) if is_build_output(path) => {}
            Some(_) => result = Cleanliness::IgnoredFiles,
            None => return Cleanliness::Changes,
        }
    }
    result
}

/// Decides whether one worktree can go. A worktree goes only when its branch
/// has a merged or closed pull request and every commit at HEAD is safe
/// elsewhere: in `origin/main`, or at the head of that pull request on GitHub.
/// A clean worktree with no pull request stays: a new session looks the same.
fn judge_worktree(facts: &WorktreeFacts, all: &Facts) -> Result<Removal, Keep> {
    let worktree = &facts.worktree;
    let path = normalize_path(&worktree.path);
    if path == normalize_path(&all.main_path) {
        return Err(Keep::MainCheckout);
    }
    if path == normalize_path(&all.current_path) {
        return Err(Keep::CurrentFolder);
    }
    if !under_worktrees_dir(&worktree.path, &all.main_path) {
        return Err(Keep::OutsideWorktreesDir);
    }
    if worktree.locked {
        return Err(Keep::Locked);
    }
    match facts.cleanliness {
        Cleanliness::Clean => {}
        Cleanliness::Changes => return Err(Keep::Uncommitted),
        Cleanliness::IgnoredFiles => return Err(Keep::IgnoredFiles),
    }
    let Some(branch) = worktree.branch.as_deref() else {
        return Err(Keep::Detached);
    };
    if branch == MAIN {
        return Err(Keep::MainCheckout);
    }
    if in_open_pull(&all.pulls, branch) {
        return Err(Keep::OpenPullRequest);
    }
    let mut finished =
        pulls_for(&all.pulls, branch).filter(|pull| !pull.from_fork && pull.state != PrState::Open);
    let Some(first) = finished.next() else {
        return Err(Keep::NoPullRequest);
    };
    let state = match finished_pull_at(&all.pulls, branch, &worktree.head) {
        Some(pull) => pull.state,
        None if facts.head_in_main => first.state,
        None => return Err(Keep::NewCommits),
    };
    Ok(Removal {
        path: worktree.path.clone(),
        branch: branch.to_string(),
        head: worktree.head.clone(),
        state,
    })
}

/// A branch can go when nothing would be lost: its tip is in `origin/main`,
/// or it is the head of a merged or closed pull request. It stays while an
/// open pull request comes from it or merges into it.
fn branch_is_done(branch: &Branch, pulls: &[PullRequest]) -> bool {
    branch.name != MAIN
        && branch.name != "HEAD"
        && !in_open_pull(pulls, &branch.name)
        && (branch.in_main || finished_pull_at(pulls, &branch.name, &branch.tip).is_some())
}

/// What `clean merged` removes, and why everything else stays.
pub fn plan(facts: &Facts) -> Plan {
    let mut plan = Plan::default();
    for worktree in &facts.worktrees {
        if worktree.worktree.prunable {
            plan.prune.push(worktree.worktree.path.clone());
            continue;
        }
        match judge_worktree(worktree, facts) {
            Ok(removal) => plan.remove_worktrees.push(removal),
            Err(keep) => plan
                .keep_worktrees
                .push((worktree.worktree.path.clone(), keep)),
        }
    }
    // Branches still checked out in a kept worktree stay, so a session that
    // has not committed yet keeps its branch here and on GitHub.
    let kept_branches: HashSet<&str> = facts
        .worktrees
        .iter()
        .filter(|w| !w.worktree.prunable)
        .filter(|w| {
            !plan
                .remove_worktrees
                .iter()
                .any(|r| r.path == w.worktree.path)
        })
        .filter_map(|w| w.worktree.branch.as_deref())
        .collect();
    plan.delete_local = facts
        .local_branches
        .iter()
        .filter(|b| !kept_branches.contains(b.name.as_str()) && branch_is_done(b, &facts.pulls))
        .cloned()
        .collect();
    plan.delete_remote = facts
        .remote_branches
        .iter()
        .filter(|b| !kept_branches.contains(b.name.as_str()) && branch_is_done(b, &facts.pulls))
        .cloned()
        .collect();
    plan
}

/// Reads `git worktree list --porcelain`.
pub fn parse_worktrees(porcelain: &str) -> Vec<Worktree> {
    let mut worktrees = Vec::new();
    let mut current: Option<Worktree> = None;
    for line in porcelain.lines() {
        if let Some(path) = line.strip_prefix("worktree ") {
            worktrees.extend(current.take());
            current = Some(Worktree {
                path: path.to_string(),
                head: String::new(),
                branch: None,
                locked: false,
                prunable: false,
            });
            continue;
        }
        let Some(worktree) = current.as_mut() else {
            continue;
        };
        let (key, value) = line.split_once(' ').unwrap_or((line, ""));
        match key {
            "HEAD" => worktree.head = value.to_string(),
            "branch" => {
                worktree.branch = Some(value.trim_start_matches("refs/heads/").to_string());
            }
            "locked" => worktree.locked = true,
            "prunable" => worktree.prunable = true,
            _ => {}
        }
    }
    worktrees.extend(current);
    worktrees
}

/// The fields `parse_pulls` reads from `gh pr list --json`.
const PR_FIELDS: &str = "headRefName,state,headRefOid,baseRefName,isCrossRepository";

/// Reads `gh pr list --json` with `PR_FIELDS`. A list of `limit` or more
/// entries may be cut off, which could hide an open pull request, so it is
/// an error.
pub fn parse_pulls(json: &str, limit: usize) -> Result<Vec<PullRequest>, String> {
    let value: Value =
        serde_json::from_str(json).map_err(|error| format!("gh pr list gave bad JSON: {error}"))?;
    let items = value.as_array().ok_or("gh pr list did not give a list")?;
    if items.len() >= limit {
        return Err(format!(
            "gh pr list returned {} pull requests, the limit; raise PR_LIMIT in crates/xtask/src/clean.rs",
            items.len()
        ));
    }
    items
        .iter()
        .map(|item| {
            let text = |key: &str| {
                item.get(key)
                    .and_then(Value::as_str)
                    .map(str::to_string)
                    .ok_or_else(|| format!("gh pr list entry has no {key}"))
            };
            let state = match text("state")?.as_str() {
                "OPEN" => PrState::Open,
                "MERGED" => PrState::Merged,
                "CLOSED" => PrState::Closed,
                other => return Err(format!("unknown pull request state {other}")),
            };
            let from_fork = item
                .get("isCrossRepository")
                .and_then(Value::as_bool)
                .ok_or("gh pr list entry has no isCrossRepository")?;
            Ok(PullRequest {
                branch: text("headRefName")?,
                state,
                head: text("headRefOid")?,
                base: text("baseRefName")?,
                from_fork,
            })
        })
        .collect()
}

/// Reads `git for-each-ref --format=%(refname:short) %(objectname)` lines.
/// `strip` is removed from the start of each name (`origin/` for remotes).
/// Names in `merged` are marked as part of `origin/main`.
pub fn parse_branches(refs: &str, merged: &str, strip: &str) -> Vec<Branch> {
    let merged: HashSet<&str> = merged.lines().map(str::trim).collect();
    refs.lines()
        .filter_map(|line| {
            let (full, tip) = line.trim().split_once(' ')?;
            let name = full.strip_prefix(strip)?;
            if name.is_empty() {
                return None;
            }
            Some(Branch {
                name: name.to_string(),
                tip: tip.to_string(),
                in_main: merged.contains(full),
            })
        })
        .collect()
}

fn state_word(state: PrState) -> &'static str {
    match state {
        PrState::Open => "open",
        PrState::Merged => "merged",
        PrState::Closed => "closed",
    }
}

fn git(args: &[&str]) -> Result<String, String> {
    capture_ok("git", args)
}

fn git_in(dir: &str, args: &[&str]) -> Result<String, String> {
    let mut all = vec!["-C", dir];
    all.extend_from_slice(args);
    git(&all)
}

fn status_of(dir: &str) -> Result<Cleanliness, String> {
    Ok(classify_status(&git_in(dir, STATUS_ARGS)?))
}

/// Deletes a local branch only if it still points at `tip`.
pub fn local_delete_args(branch: &Branch) -> Vec<String> {
    vec![
        "update-ref".to_string(),
        "-d".to_string(),
        format!("refs/heads/{}", branch.name),
        branch.tip.clone(),
    ]
}

/// Deletes remote branches in one push, each only if it still points at the
/// tip that was checked. A branch that moved is refused by the remote.
pub fn remote_delete_args(remote: &str, branches: &[&Branch]) -> Vec<String> {
    let mut args = vec!["push".to_string(), remote.to_string()];
    for branch in branches {
        args.push(format!(
            "--force-with-lease=refs/heads/{}:{}",
            branch.name, branch.tip
        ));
    }
    for branch in branches {
        args.push(format!(":refs/heads/{}", branch.name));
    }
    args
}

/// Reads every fact `plan` needs. Fetches first so `origin/main` is current.
fn gather() -> Result<Facts, String> {
    git(&["fetch", REMOTE, "--prune", "--quiet"])?;
    let current_path = git(&["rev-parse", "--show-toplevel"])?.trim().to_string();
    let listed = parse_worktrees(&git(&["worktree", "list", "--porcelain"])?);
    let main_path = listed
        .first()
        .map(|w| w.path.clone())
        .ok_or("git listed no worktrees")?;
    let mut worktrees = Vec::new();
    for worktree in listed {
        let (cleanliness, head_in_main) = if worktree.prunable {
            (Cleanliness::Clean, false)
        } else {
            let in_main = capture(
                "git",
                ["merge-base", "--is-ancestor", worktree.head.as_str(), BASE],
            )?
            .success;
            (status_of(&worktree.path)?, in_main)
        };
        worktrees.push(WorktreeFacts {
            worktree,
            cleanliness,
            head_in_main,
        });
    }
    let format = "--format=%(refname:short) %(objectname)";
    let local_branches = parse_branches(
        &git(&["for-each-ref", "refs/heads", format])?,
        &git(&["branch", "--merged", BASE, "--format=%(refname:short)"])?,
        "",
    );
    let remote_branches = parse_branches(
        &git(&["for-each-ref", "refs/remotes/origin", format])?,
        &git(&[
            "branch",
            "-r",
            "--merged",
            BASE,
            "--format=%(refname:short)",
        ])?,
        "origin/",
    );
    let limit = PR_LIMIT.to_string();
    let pulls = parse_pulls(
        &capture_ok(
            "gh",
            [
                "pr", "list", "--state", "all", "--limit", &limit, "--json", PR_FIELDS,
            ],
        )?,
        PR_LIMIT,
    )?;
    Ok(Facts {
        main_path,
        current_path,
        worktrees,
        local_branches,
        remote_branches,
        pulls,
    })
}

pub fn merged(yes: bool) -> Result<(), String> {
    let facts = gather()?;
    let plan = plan(&facts);
    print_plan(&plan);
    if !yes {
        println!(
            "\nDry run: nothing was removed. Run `cargo xtask clean merged --yes` to remove the items above."
        );
        return Ok(());
    }
    carry_out(&plan)
}

fn print_plan(plan: &Plan) {
    let sizes: Vec<u64> = plan
        .remove_worktrees
        .iter()
        .map(|r| disk::folder_size(r.path.as_ref()))
        .collect();
    let total: u64 = sizes.iter().sum();
    println!(
        "Worktrees to remove ({}, {}):",
        plan.remove_worktrees.len(),
        format_size(total)
    );
    for (removal, size) in plan.remove_worktrees.iter().zip(&sizes) {
        println!(
            "  {:>9}  {}  ({}, pull request {})",
            format_size(*size),
            removal.path,
            removal.branch,
            state_word(removal.state)
        );
    }
    println!("Worktrees kept ({}):", plan.keep_worktrees.len());
    for (path, keep) in &plan.keep_worktrees {
        println!("  {path}  ({})", keep.reason());
    }
    if !plan.prune.is_empty() {
        println!(
            "Worktree entries whose folder is gone ({}):",
            plan.prune.len()
        );
        for path in &plan.prune {
            println!("  {path}");
        }
    }
    println!("Local branches to delete ({}):", plan.delete_local.len());
    for branch in &plan.delete_local {
        println!("  {}", branch.name);
    }
    println!("Remote branches to delete ({}):", plan.delete_remote.len());
    for branch in &plan.delete_remote {
        println!("  {REMOTE}/{}", branch.name);
    }
}

/// Removes what the plan lists. A failed step is reported and the rest goes
/// on; a branch whose worktree could not be removed is left alone.
fn carry_out(plan: &Plan) -> Result<(), String> {
    let mut failures = Vec::new();
    let mut stuck_branches = HashSet::new();
    for removal in &plan.remove_worktrees {
        // Measuring sizes takes a while; look again right before removing.
        let head = git_in(&removal.path, &["rev-parse", "HEAD"]).map(|h| h.trim().to_string());
        let status = status_of(&removal.path);
        if head.as_deref() != Ok(removal.head.as_str()) || status != Ok(Cleanliness::Clean) {
            stuck_branches.insert(removal.branch.as_str());
            println!("left {} alone: it changed since the plan", removal.path);
            continue;
        }
        // No --force: git itself refuses a worktree with changes.
        match git(&[
            "-c",
            "status.showUntrackedFiles=all",
            "worktree",
            "remove",
            &removal.path,
        ]) {
            Ok(_) => println!("removed worktree {}", removal.path),
            Err(error) => {
                stuck_branches.insert(removal.branch.as_str());
                failures.push(format!("worktree {}: {error}", removal.path));
            }
        }
    }
    if !plan.prune.is_empty()
        && let Err(error) = git(&["worktree", "prune"])
    {
        failures.push(format!("worktree prune: {error}"));
    }
    for branch in &plan.delete_local {
        if stuck_branches.contains(branch.name.as_str()) {
            continue;
        }
        match capture_ok("git", local_delete_args(branch)) {
            Ok(_) => println!("deleted branch {}", branch.name),
            Err(error) => failures.push(format!("branch {}: {error}", branch.name)),
        }
    }
    let remote: Vec<&Branch> = plan
        .delete_remote
        .iter()
        .filter(|branch| !stuck_branches.contains(branch.name.as_str()))
        .collect();
    if !remote.is_empty() {
        match capture_ok("git", remote_delete_args(REMOTE, &remote)) {
            Ok(_) => println!("deleted {} remote branches", remote.len()),
            Err(error) => failures.push(format!("remote branches: {error}")),
        }
    }
    if failures.is_empty() {
        println!("Done.");
        Ok(())
    } else {
        Err(format!(
            "{} steps failed:\n  {}",
            failures.len(),
            failures.join("\n  ")
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MAIN_PATH: &str = "D:/werdy";
    const DONE: &str = "aaa";
    const LATER: &str = "bbb";

    fn tree(name: &str, head: &str) -> Worktree {
        Worktree {
            path: format!("{MAIN_PATH}/.claude/worktrees/{name}"),
            head: head.to_string(),
            branch: Some(format!("claude/{name}")),
            locked: false,
            prunable: false,
        }
    }

    fn facts_of(worktree: Worktree, dirty: bool, head_in_main: bool) -> WorktreeFacts {
        WorktreeFacts {
            worktree,
            cleanliness: if dirty {
                Cleanliness::Changes
            } else {
                Cleanliness::Clean
            },
            head_in_main,
        }
    }

    fn pull(name: &str, state: PrState, head: &str) -> PullRequest {
        PullRequest {
            branch: format!("claude/{name}"),
            state,
            head: head.to_string(),
            base: MAIN.to_string(),
            from_fork: false,
        }
    }

    fn main_checkout() -> WorktreeFacts {
        facts_of(
            Worktree {
                path: MAIN_PATH.to_string(),
                head: DONE.to_string(),
                branch: Some(MAIN.to_string()),
                locked: false,
                prunable: false,
            },
            false,
            true,
        )
    }

    fn facts(worktrees: Vec<WorktreeFacts>, pulls: Vec<PullRequest>) -> Facts {
        let mut all = vec![main_checkout()];
        all.extend(worktrees);
        Facts {
            main_path: MAIN_PATH.to_string(),
            current_path: MAIN_PATH.to_string(),
            worktrees: all,
            local_branches: Vec::new(),
            remote_branches: Vec::new(),
            pulls,
        }
    }

    fn kept(plan: &Plan, name: &str) -> Option<Keep> {
        plan.keep_worktrees
            .iter()
            .find(|(path, _)| path.ends_with(name))
            .map(|(_, keep)| *keep)
    }

    fn branch(name: &str, tip: &str, in_main: bool) -> Branch {
        Branch {
            name: name.to_string(),
            tip: tip.to_string(),
            in_main,
        }
    }

    #[test]
    fn a_clean_worktree_of_a_merged_pull_request_is_removed() {
        let plan = plan(&facts(
            vec![facts_of(tree("done", DONE), false, true)],
            vec![pull("done", PrState::Merged, DONE)],
        ));
        assert_eq!(
            plan.remove_worktrees,
            vec![Removal {
                path: format!("{MAIN_PATH}/.claude/worktrees/done"),
                branch: "claude/done".to_string(),
                head: DONE.to_string(),
                state: PrState::Merged,
            }]
        );
        assert_eq!(kept(&plan, "werdy"), Some(Keep::MainCheckout));
    }

    #[test]
    fn a_squash_merged_branch_counts_when_head_is_the_pull_request_head() {
        let plan = plan(&facts(
            vec![facts_of(tree("squash", LATER), false, false)],
            vec![pull("squash", PrState::Merged, LATER)],
        ));
        assert_eq!(plan.remove_worktrees.len(), 1);
    }

    #[test]
    fn a_closed_pull_request_counts_when_its_head_is_on_github() {
        let plan = plan(&facts(
            vec![facts_of(tree("closed", LATER), false, false)],
            vec![pull("closed", PrState::Closed, LATER)],
        ));
        assert_eq!(plan.remove_worktrees[0].state, PrState::Closed);
    }

    #[test]
    fn uncommitted_or_untracked_changes_keep_a_merged_worktree() {
        let plan = plan(&facts(
            vec![facts_of(tree("dirty", DONE), true, true)],
            vec![pull("dirty", PrState::Merged, DONE)],
        ));
        assert!(plan.remove_worktrees.is_empty());
        assert_eq!(kept(&plan, "dirty"), Some(Keep::Uncommitted));
    }

    #[test]
    fn ignored_files_outside_build_output_keep_a_merged_worktree() {
        let mut secret = facts_of(tree("secret", DONE), false, true);
        secret.cleanliness = Cleanliness::IgnoredFiles;
        let plan = plan(&facts(
            vec![secret],
            vec![pull("secret", PrState::Merged, DONE)],
        ));
        assert!(plan.remove_worktrees.is_empty());
        assert_eq!(kept(&plan, "secret"), Some(Keep::IgnoredFiles));
    }

    #[test]
    fn status_with_only_build_output_is_clean() {
        let status = "!! target/\n!! target-android/\n!! spikes/signin-dioxus/target/\n\
                      !! web/node_modules/\n!! supabase/functions/flag-scan/generated/\n";
        assert_eq!(classify_status(status), Cleanliness::Clean);
        assert_eq!(classify_status(""), Cleanliness::Clean);
    }

    #[test]
    fn status_with_a_secret_or_signing_folder_is_not_clean() {
        for secret in [
            ".env",
            "release.jks",
            "crates/werdy-app/upload.keystore",
            ".android-signing/",
            "target-release-signing/",
            "spikes/signin-dioxus/run.log",
        ] {
            let status = format!("!! target/\n!! {secret}\n");
            assert_eq!(
                classify_status(&status),
                Cleanliness::IgnoredFiles,
                "{secret}"
            );
        }
    }

    #[test]
    fn status_with_changes_or_untracked_files_has_changes() {
        assert_eq!(classify_status(" M src/lib.rs\n"), Cleanliness::Changes);
        assert_eq!(
            classify_status("!! .env\n?? notes.md\n"),
            Cleanliness::Changes
        );
    }

    #[test]
    fn status_args_ignore_the_user_untracked_files_setting() {
        assert!(STATUS_ARGS.contains(&"status.showUntrackedFiles=all"));
        assert!(STATUS_ARGS.contains(&"--untracked-files=all"));
        assert!(STATUS_ARGS.contains(&"--ignored=matching"));
    }

    #[test]
    fn a_pull_request_from_a_fork_does_not_approve_removing_a_worktree() {
        let mut fork = pull("same-name", PrState::Closed, DONE);
        fork.from_fork = true;
        let mut all = facts(
            vec![facts_of(tree("same-name", DONE), false, true)],
            vec![fork],
        );
        all.local_branches = vec![branch("claude/same-name", LATER, false)];
        let plan = plan(&all);
        assert_eq!(kept(&plan, "same-name"), Some(Keep::NoPullRequest));
        assert!(plan.delete_local.is_empty());
    }

    #[test]
    fn a_branch_that_an_open_pull_request_merges_into_stays() {
        let mut stacked = pull("child", PrState::Open, LATER);
        stacked.base = "feature/base".to_string();
        let mut all = facts(vec![], vec![stacked]);
        all.local_branches = vec![branch("feature/base", DONE, true)];
        all.remote_branches = all.local_branches.clone();
        let plan = plan(&all);
        assert!(plan.delete_local.is_empty());
        assert!(plan.delete_remote.is_empty());
    }

    #[test]
    fn deletes_name_the_tip_that_was_checked() {
        let one = branch("claude/a", "111", true);
        let two = branch("claude/b", "222", true);
        assert_eq!(
            local_delete_args(&one),
            vec!["update-ref", "-d", "refs/heads/claude/a", "111"]
        );
        assert_eq!(
            remote_delete_args("origin", &[&one, &two]),
            vec![
                "push",
                "origin",
                "--force-with-lease=refs/heads/claude/a:111",
                "--force-with-lease=refs/heads/claude/b:222",
                ":refs/heads/claude/a",
                ":refs/heads/claude/b",
            ]
        );
    }

    /// Runs git in `dir` with a fixed identity, so the test needs no config.
    fn git_at(dir: &std::path::Path, args: &[&str]) -> crate::process::Captured {
        let mut all = vec![
            "-C",
            dir.to_str().unwrap(),
            "-c",
            "user.name=test",
            "-c",
            "user.email=test@example.test",
            "-c",
            "commit.gpgsign=false",
        ];
        all.extend_from_slice(args);
        capture("git", all).unwrap()
    }

    fn tip_of(dir: &std::path::Path, reference: &str) -> String {
        git_at(dir, &["rev-parse", reference])
            .stdout
            .trim()
            .to_string()
    }

    #[test]
    fn a_branch_that_moved_after_the_plan_is_not_deleted() {
        let root = std::env::temp_dir().join(format!("xtask-clean-{}", std::process::id()));
        let remote = root.join("remote.git");
        let work = root.join("work");
        std::fs::create_dir_all(&work).unwrap();
        assert!(git_at(&root, &["init", "-q", "--bare", "remote.git"]).success);
        assert!(git_at(&work, &["init", "-q", "-b", "main"]).success);
        assert!(
            git_at(
                &work,
                &["remote", "add", "origin", remote.to_str().unwrap()]
            )
            .success
        );
        assert!(git_at(&work, &["commit", "-q", "--allow-empty", "-m", "one"]).success);
        for name in ["moved", "still"] {
            assert!(git_at(&work, &["branch", name]).success);
            assert!(git_at(&work, &["push", "-q", "origin", name]).success);
        }
        let planned = |name: &str| branch(name, &tip_of(&work, "main"), true);
        let (moved, still) = (planned("moved"), planned("still"));
        // Another session commits to `moved` and pushes it after the plan.
        assert!(git_at(&work, &["checkout", "-q", "moved"]).success);
        assert!(git_at(&work, &["commit", "-q", "--allow-empty", "-m", "two"]).success);
        assert!(git_at(&work, &["push", "-q", "origin", "moved"]).success);
        assert!(git_at(&work, &["checkout", "-q", "main"]).success);

        let args = local_delete_args(&moved);
        let local_moved = git_at(&work, &args.iter().map(String::as_str).collect::<Vec<_>>());
        let args = local_delete_args(&still);
        let local_still = git_at(&work, &args.iter().map(String::as_str).collect::<Vec<_>>());
        let args = remote_delete_args("origin", &[&moved, &still]);
        git_at(&work, &args.iter().map(String::as_str).collect::<Vec<_>>());
        let on_remote = git_at(&remote, &["branch", "--format=%(refname:short)"]).stdout;
        let local = git_at(&work, &["branch", "--format=%(refname:short)"]).stdout;
        // Test cleanup of its own temp folder, not a repo file.
        let _ = std::fs::remove_dir_all(&root);

        assert!(!local_moved.success, "a moved local branch is refused");
        assert!(local_still.success);
        assert!(local.contains("moved") && !local.contains("still"));
        assert!(on_remote.contains("moved"), "a moved remote branch stays");
        assert!(!on_remote.contains("still"), "an unchanged one is deleted");
    }

    #[test]
    fn commits_after_the_merge_keep_the_worktree() {
        let plan = plan(&facts(
            vec![facts_of(tree("more", LATER), false, false)],
            vec![pull("more", PrState::Merged, DONE)],
        ));
        assert_eq!(kept(&plan, "more"), Some(Keep::NewCommits));
    }

    #[test]
    fn a_new_session_with_no_pull_request_is_kept_even_at_main() {
        let plan = plan(&facts(
            vec![facts_of(tree("fresh", DONE), false, true)],
            vec![],
        ));
        assert_eq!(kept(&plan, "fresh"), Some(Keep::NoPullRequest));
    }

    #[test]
    fn an_open_pull_request_keeps_the_worktree_even_beside_an_old_merged_one() {
        let plan = plan(&facts(
            vec![facts_of(tree("again", DONE), false, true)],
            vec![
                pull("again", PrState::Merged, DONE),
                pull("again", PrState::Open, DONE),
            ],
        ));
        assert_eq!(kept(&plan, "again"), Some(Keep::OpenPullRequest));
    }

    #[test]
    fn the_current_folder_locked_detached_and_outside_worktrees_are_kept() {
        let mut locked = tree("locked", DONE);
        locked.locked = true;
        let mut detached = tree("detached", DONE);
        detached.branch = None;
        let mut outside = tree("x", DONE);
        outside.path = "C:/Temp/debate-review".to_string();
        let mut all = facts(
            vec![
                facts_of(tree("here", DONE), false, true),
                facts_of(locked, false, true),
                facts_of(detached, false, true),
                facts_of(outside, false, true),
            ],
            vec![
                pull("here", PrState::Merged, DONE),
                pull("locked", PrState::Merged, DONE),
                pull("x", PrState::Merged, DONE),
            ],
        );
        all.current_path = format!("{MAIN_PATH}\\.claude\\worktrees\\HERE\\");
        let plan = plan(&all);
        assert!(plan.remove_worktrees.is_empty());
        assert_eq!(kept(&plan, "here"), Some(Keep::CurrentFolder));
        assert_eq!(kept(&plan, "locked"), Some(Keep::Locked));
        assert_eq!(kept(&plan, "detached"), Some(Keep::Detached));
        assert_eq!(
            kept(&plan, "debate-review"),
            Some(Keep::OutsideWorktreesDir)
        );
    }

    #[test]
    fn a_missing_folder_is_pruned_not_removed() {
        let mut gone = tree("gone", DONE);
        gone.prunable = true;
        let plan = plan(&facts(vec![facts_of(gone, false, false)], vec![]));
        assert_eq!(plan.prune.len(), 1);
        assert!(
            plan.keep_worktrees
                .iter()
                .all(|(p, _)| !p.ends_with("gone"))
        );
    }

    #[test]
    fn branches_merged_or_at_a_finished_pull_request_are_deleted() {
        let mut all = facts(
            vec![
                facts_of(tree("done", DONE), false, true),
                facts_of(tree("fresh", DONE), false, true),
            ],
            vec![
                pull("done", PrState::Merged, DONE),
                pull("squash", PrState::Merged, LATER),
                pull("open", PrState::Open, DONE),
            ],
        );
        let names = [
            branch("main", DONE, true),
            branch("claude/done", DONE, true),
            branch("claude/fresh", DONE, true),
            branch("claude/squash", LATER, false),
            branch("claude/open", DONE, true),
            branch("claude/unmerged", LATER, false),
            branch("old/merged", DONE, true),
        ];
        all.local_branches = names.to_vec();
        all.remote_branches = names.to_vec();
        all.remote_branches.push(branch("HEAD", DONE, true));
        let plan = plan(&all);
        let expected = vec!["claude/done", "claude/squash", "old/merged"];
        let names = |list: &[Branch]| list.iter().map(|b| b.name.clone()).collect::<Vec<_>>();
        assert_eq!(names(&plan.delete_local), expected);
        assert_eq!(names(&plan.delete_remote), expected);
    }

    #[test]
    fn the_branch_of_a_kept_worktree_stays_even_when_merged() {
        let mut all = facts(
            vec![facts_of(tree("dirty", DONE), true, true)],
            vec![pull("dirty", PrState::Merged, DONE)],
        );
        all.local_branches = vec![branch("claude/dirty", DONE, true)];
        all.remote_branches = all.local_branches.clone();
        let plan = plan(&all);
        assert!(plan.delete_local.is_empty());
        assert!(plan.delete_remote.is_empty());
    }

    #[test]
    fn worktree_porcelain_is_read_with_flags() {
        let text = "worktree D:/werdy\nHEAD 111\nbranch refs/heads/main\n\n\
                    worktree C:/Temp/review\nHEAD 222\ndetached\n\n\
                    worktree D:/werdy/.claude/worktrees/a\nHEAD 333\nbranch refs/heads/claude/a\nlocked reason\n\n\
                    worktree D:/werdy/.claude/worktrees/b\nHEAD 444\nbranch refs/heads/claude/b\nprunable gitdir file points to non-existent location\n";
        let trees = parse_worktrees(text);
        assert_eq!(trees.len(), 4);
        assert_eq!(trees[0].branch.as_deref(), Some("main"));
        assert_eq!(trees[1].branch, None);
        assert_eq!(trees[1].head, "222");
        assert!(trees[2].locked && !trees[2].prunable);
        assert_eq!(trees[2].branch.as_deref(), Some("claude/a"));
        assert!(trees[3].prunable);
    }

    #[test]
    fn pull_requests_are_read_from_gh_json() {
        let json = r#"[{"headRefName":"claude/a","state":"MERGED","headRefOid":"111",
                        "baseRefName":"main","isCrossRepository":false},
                       {"headRefName":"claude/b","state":"OPEN","headRefOid":"222",
                        "baseRefName":"claude/a","isCrossRepository":true}]"#;
        let pulls = parse_pulls(json, PR_LIMIT).unwrap();
        assert_eq!(pulls[0], pull("a", PrState::Merged, "111"));
        assert_eq!(pulls[1].state, PrState::Open);
        assert_eq!(pulls[1].base, "claude/a");
        assert!(pulls[1].from_fork);
        let drafty = r#"[{"headRefName":"a","state":"DRAFTY","headRefOid":"1",
                          "baseRefName":"main","isCrossRepository":false}]"#;
        assert!(parse_pulls(drafty, PR_LIMIT).is_err());
        assert!(parse_pulls("not json", PR_LIMIT).is_err());
    }

    #[test]
    fn a_pull_request_list_at_the_limit_is_an_error() {
        let one = r#"[{"headRefName":"a","state":"OPEN","headRefOid":"1",
                       "baseRefName":"main","isCrossRepository":false}]"#;
        assert!(parse_pulls(one, 2).is_ok());
        let error = parse_pulls(one, 1).unwrap_err();
        assert!(error.contains("limit"));
    }

    #[test]
    fn remote_refs_lose_the_prefix_and_origin_itself_is_skipped() {
        let refs = "origin 111\norigin/main 111\norigin/claude/a 222\norigin/claude/b 333\n";
        let merged = "origin\norigin/main\norigin/claude/a\n";
        let branches = parse_branches(refs, merged, "origin/");
        assert_eq!(
            branches,
            vec![
                branch("main", "111", true),
                branch("claude/a", "222", true),
                branch("claude/b", "333", false),
            ]
        );
    }
}
