//! Turns the words after `cargo xtask` into a command. No side effects.

use crate::pr::CommentOptions;

pub const DEFAULT_TIMEOUT_MINS: u64 = 20;

pub const HELP: &str = "\
cargo xtask <job>

  gates [--android] [--dry-run]
      Run the CI gates locally: fmt, clippy, tests, wasm clippy.
      --android also runs the Android clippy and the debug APK build.
      --dry-run prints the commands without running them.
      On Windows, a step that fails with os error 5 (access denied)
      or 32 (file in use by another process) is run once more.

  ci-scope <base> [pr-head]
      On a push compare base to HEAD. For a PR compare its head to the
      common ancestor with base. Print true when app checks are needed.
      An unavailable comparison runs the full suite.

  pages can-publish <candidate> <main> <live>
      Print true when the tested candidate can replace the live deployment.
      Pass an empty live commit for the first publication.

  apk inspect <file.apk>
      Print package, version, SDK levels, CPU types and signer.
      Exits with an error when phones would refuse the APK, when the
      signature does not verify, or when it is not signed with the
      release key (the debug key, or any other key).

  pr comments <number> [--all] [--full]
      Print review threads, unresolved first. --all adds resolved
      threads. --full prints whole comment bodies.

  pr wait-review <number> [--timeout-mins N]
      Wait until CodeRabbit finishes on the PR's latest commit.
      Checks every 30 seconds; gives up after N minutes (default 20).

  site check
      Build the landing site in landing/ (npm ci, npm run build) and check
      the result: the same keys in ar.json and en.json, lang and dir on
      every page, a title and a description on every page, and no file
      loaded from another host. Needs Node and npm.

  palettes [--check]
      Write every file that holds the colour palettes from
      data/palettes.toml: the palette rules in tokens.css, the start
      colours in index.html, the Rust table in werdy-store and the table
      in docs/design/tokens.md. --check writes nothing and fails when a
      file is out of date. Run it after you change the data file.

  release check-tag <tag>
      Check that the tag is v + the version in crates/werdy-app/Cargo.toml
      and print the version. The release workflow runs it first.

  cohort list
  cohort create <name>
  cohort add-mentor <cohort> <email>
  cohort remove-mentor <cohort> <email>
      Create cohorts and appoint their mentors (decision 0053). Needs psql and
      SUPABASE_DB_URL. Refuses a mentor over the cohort_watcher_limit setting.
      Quote a name with spaces: cohort add-mentor \"Cohort 1\" a@gmail.com

  clean merged [--yes]
      List worktrees under .claude/worktrees whose pull request is merged
      or closed and whose HEAD is in origin/main or at the pull request
      head, with sizes, plus local and remote branches already merged.
      Dry run by default; --yes removes them. Never touches a worktree
      with uncommitted or untracked changes, the main checkout, main, or
      a worktree with no pull request yet.

  icons
      Draw every app icon from crates/werdy-app/assets/tokens.css: the
      default icon (web, PWA, favicon, Android launcher) in the default
      palette's colours, so a palette change needs no hand edits.

  disk
      Free space on the repo's drive and the biggest worktrees. Warns
      under 20 GB.

  help
      Show this text.
";

#[derive(Debug, PartialEq, Eq)]
pub enum Command {
    Help,
    Gates {
        android: bool,
        dry_run: bool,
    },
    CiScope {
        base: String,
        pr_head: Option<String>,
    },
    PagesCanPublish {
        candidate: String,
        main: String,
        live: String,
    },
    ApkInspect {
        path: String,
    },
    PrComments {
        number: u32,
        options: CommentOptions,
    },
    PrWaitReview {
        number: u32,
        timeout_mins: u64,
    },
    ReleaseCheckTag {
        tag: String,
    },
    Palettes {
        check: bool,
    },
    SiteCheck,
    CleanMerged {
        yes: bool,
    },
    Disk,
    Icons,
    CohortList,
    CohortCreate {
        name: String,
    },
    CohortAddMentor {
        cohort: String,
        email: String,
    },
    CohortRemoveMentor {
        cohort: String,
        email: String,
    },
}

pub fn parse(args: &[String]) -> Result<Command, String> {
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    match words.as_slice() {
        [] | ["help"] | ["--help"] | ["-h"] => Ok(Command::Help),
        ["gates", flags @ ..] => {
            check_flags(flags, &["--android", "--dry-run"])?;
            Ok(Command::Gates {
                android: flags.contains(&"--android"),
                dry_run: flags.contains(&"--dry-run"),
            })
        }
        ["ci-scope", base, rest @ ..] if rest.len() <= 1 => Ok(Command::CiScope {
            base: (*base).to_string(),
            pr_head: rest.first().map(|head| (*head).to_string()),
        }),
        ["pages", "can-publish", candidate, main, live] => Ok(Command::PagesCanPublish {
            candidate: (*candidate).to_string(),
            main: (*main).to_string(),
            live: (*live).to_string(),
        }),
        ["apk", "inspect", path] => Ok(Command::ApkInspect {
            path: (*path).to_string(),
        }),
        ["pr", "comments", number, flags @ ..] => {
            check_flags(flags, &["--all", "--full"])?;
            Ok(Command::PrComments {
                number: pr_number(number)?,
                options: CommentOptions {
                    all: flags.contains(&"--all"),
                    full: flags.contains(&"--full"),
                },
            })
        }
        ["pr", "wait-review", number] => Ok(Command::PrWaitReview {
            number: pr_number(number)?,
            timeout_mins: DEFAULT_TIMEOUT_MINS,
        }),
        ["pr", "wait-review", number, "--timeout-mins", minutes] => Ok(Command::PrWaitReview {
            number: pr_number(number)?,
            timeout_mins: minutes
                .parse()
                .map_err(|_| format!("--timeout-mins wants a whole number, got {minutes}"))?,
        }),
        ["release", "check-tag", tag] => Ok(Command::ReleaseCheckTag {
            tag: (*tag).to_string(),
        }),
        ["site", "check"] => Ok(Command::SiteCheck),
        ["palettes", flags @ ..] => {
            check_flags(flags, &["--check"])?;
            Ok(Command::Palettes {
                check: flags.contains(&"--check"),
            })
        }
        ["clean", "merged", flags @ ..] => {
            check_flags(flags, &["--yes"])?;
            Ok(Command::CleanMerged {
                yes: flags.contains(&"--yes"),
            })
        }
        ["disk"] => Ok(Command::Disk),
        ["icons"] => Ok(Command::Icons),
        ["cohort", "list"] => Ok(Command::CohortList),
        ["cohort", "create", name] => Ok(Command::CohortCreate {
            name: (*name).to_string(),
        }),
        ["cohort", "add-mentor", cohort, email] => Ok(Command::CohortAddMentor {
            cohort: (*cohort).to_string(),
            email: (*email).to_string(),
        }),
        ["cohort", "remove-mentor", cohort, email] => Ok(Command::CohortRemoveMentor {
            cohort: (*cohort).to_string(),
            email: (*email).to_string(),
        }),
        _ => Err(format!(
            "unknown command `{}`. Run `cargo xtask help`.",
            words.join(" ")
        )),
    }
}

fn check_flags(flags: &[&str], allowed: &[&str]) -> Result<(), String> {
    match flags.iter().find(|flag| !allowed.contains(flag)) {
        Some(flag) => Err(format!(
            "unknown flag {flag}. Allowed here: {}",
            allowed.join(", ")
        )),
        None => Ok(()),
    }
}

fn pr_number(text: &str) -> Result<u32, String> {
    text.trim_start_matches('#')
        .parse()
        .map_err(|_| format!("expected a PR number, got {text}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_words(line: &str) -> Result<Command, String> {
        let args: Vec<String> = line.split_whitespace().map(String::from).collect();
        parse(&args)
    }

    #[test]
    fn no_words_shows_help() {
        assert_eq!(parse_words(""), Ok(Command::Help));
    }

    #[test]
    fn gates_reads_both_flags_in_any_order() {
        assert_eq!(
            parse_words("gates --dry-run --android"),
            Ok(Command::Gates {
                android: true,
                dry_run: true
            })
        );
    }

    #[test]
    fn unknown_flag_is_an_error_not_ignored() {
        let error = parse_words("gates --andriod").unwrap_err();
        assert!(error.contains("--andriod"));
    }

    #[test]
    fn pr_number_may_start_with_a_hash() {
        assert_eq!(
            parse_words("pr comments #82 --all"),
            Ok(Command::PrComments {
                number: 82,
                options: CommentOptions {
                    all: true,
                    full: false
                }
            })
        );
        assert_eq!(
            parse_words("pr comments 82 --full --all"),
            Ok(Command::PrComments {
                number: 82,
                options: CommentOptions {
                    all: true,
                    full: true
                }
            })
        );
    }

    #[test]
    fn wait_review_uses_default_timeout_unless_given() {
        assert_eq!(
            parse_words("pr wait-review 80"),
            Ok(Command::PrWaitReview {
                number: 80,
                timeout_mins: DEFAULT_TIMEOUT_MINS
            })
        );
        assert_eq!(
            parse_words("pr wait-review 80 --timeout-mins 5"),
            Ok(Command::PrWaitReview {
                number: 80,
                timeout_mins: 5
            })
        );
    }

    #[test]
    fn release_check_tag_takes_one_tag() {
        assert_eq!(
            parse_words("release check-tag v0.1.2"),
            Ok(Command::ReleaseCheckTag {
                tag: "v0.1.2".to_string()
            })
        );
        assert!(parse_words("release check-tag").is_err());
    }

    #[test]
    fn cohort_commands_parse_with_quoted_names() {
        let args: Vec<String> = ["cohort", "add-mentor", "Cohort 1", "a@b.test"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert_eq!(
            parse(&args),
            Ok(Command::CohortAddMentor {
                cohort: "Cohort 1".to_string(),
                email: "a@b.test".to_string()
            })
        );
        assert_eq!(parse_words("cohort list"), Ok(Command::CohortList));
        assert_eq!(
            parse(&["cohort".into(), "create".into(), "Cohort 1".into()]),
            Ok(Command::CohortCreate {
                name: "Cohort 1".into(),
            })
        );
        assert_eq!(
            parse(&[
                "cohort".into(),
                "remove-mentor".into(),
                "Cohort 1".into(),
                "a@b.test".into()
            ]),
            Ok(Command::CohortRemoveMentor {
                cohort: "Cohort 1".into(),
                email: "a@b.test".into(),
            })
        );
        assert!(parse_words("cohort add-mentor onlyone").is_err());
    }

    #[test]
    fn clean_merged_is_a_dry_run_unless_yes_is_given() {
        assert_eq!(
            parse_words("clean merged"),
            Ok(Command::CleanMerged { yes: false })
        );
        assert_eq!(
            parse_words("clean merged --yes"),
            Ok(Command::CleanMerged { yes: true })
        );
        assert!(parse_words("clean merged --force").is_err());
        assert!(parse_words("clean").is_err());
        assert_eq!(parse_words("disk"), Ok(Command::Disk));
    }

    #[test]
    fn palettes_writes_unless_check_is_given() {
        assert_eq!(
            parse_words("palettes"),
            Ok(Command::Palettes { check: false })
        );
        assert_eq!(
            parse_words("palettes --check"),
            Ok(Command::Palettes { check: true })
        );
        assert!(parse_words("palettes --fix").is_err());
        assert!(HELP.contains("palettes [--check]"));
    }

    #[test]
    fn site_check_takes_no_arguments() {
        assert_eq!(parse_words("site check"), Ok(Command::SiteCheck));
        assert!(parse_words("site").is_err());
        assert!(parse_words("site check --fast").is_err());
        assert!(HELP.contains("site check"));
    }

    #[test]
    fn bad_numbers_are_errors() {
        assert!(parse_words("pr comments abc").is_err());
        assert!(parse_words("pr wait-review 80 --timeout-mins soon").is_err());
    }
}
