# 2026-12-23: plan for every open issue

## Asked

Plan all open issues that nothing outside our hands blocks, and prepare them so the owner can answer questions, get interviewed and do his own checks when he is home. The owner answered the same evening, then asked for a handoff so he can continue from his PC.

## Start here (handoff)

**Done in this session**

* Closed as done: #498, #426, #216, #215, #171, #442, #443, #445, #448. Closed as not planned: #218 and #422. Pull request #487 (Excel and CSV import) was closed without merging.
* Merged #516 (import works once). The owner said import works.
* #490: merged `main` into its branch `claude/happy-curie-29lz5y`, solved the conflicts and added the render test the review asked for. App tests (792) and native clippy pass.
* Later the same day: #490 has green CI, and its debate review (Claude and Codex) found nothing. It was waiting for the owner's look at the row. It merged later on 2026-12-23, and its review thread is resolved.
* Transcribed the adhkar pictures into `docs/context/adhkar-texts.md` and installed the `ui-research` skill.
* 2026-12-24: the owner read the lists and answered (Part 1). An agent checked the tashkil against hadith and Hisn al Muslim pages and added a proposed text to `docs/context/adhkar-texts.md`.

**Next, in order**

1. #490: merged. Nothing left to do on it.
2. #506, then #411 (part 3 below has the cause and the first test of each).
3. Release 0.9.0. The model is #477: version, What's new, release notes, then the tag. `main` had 28 commits after 0.8.6 before this session. The owner marks a release stable himself (0065).
4. #495, sync the sign up window. It needs a migration, and #301 may need one too, so do them one at a time.
5. Prototypes for adhkar (#173) and Quran tracking (#423) before any code.
6. #484 printing trial, #384 iPhone build trial, #301 and #379, each on its own.

**Still open with the owner**

* The adhkar texts: his proofreading of `docs/context/adhkar-texts.md`, and whether he accepts the proposed marks in it. Do not fix or fill them from memory.
* The adhkar sources: the pictures print none. The file lists what source pages report. Some items carry a weak label there, and «حسبي الله» (7 times) is labelled fabricated on one page while others accept it. He decides what stays.
* The wording the app shows for «الصلاة على النبي»: ___.

## Found

* Weights (#224, #225, #227, #228, #230) are fully built and reviewed on `feature/weights`, held since 2026-12-10. A trial merge into `main` conflicts in 27 files.
* Import, streaks and cohorts had all their tickets closed, and most of the refactor was done.
* The newest stable Android release is 0.8.1.

## Part 1: decided by the owner, 2026-12-23

* **Weights are parked.** Do not merge `feature/weights`. Leave its issues open (#105, #214, #221, #224, #225, #227, #228, #230).
* **#243** (more marks per prayer) stays parked.
* **Release 0.9.0** comes before the new features.
* **Reminders** (#520) work on his phone.
* **`SUPABASE_PROJECT_REF`**: he adds the variable later.
* **Refactor:** close most of it, park what was planned for after weights, and use a separate session only if some of it is still needed.
* **#379:** the deed editor gets a "counts toward" list where the person picks the habit. No guessing from the name.
* **#301:** two roles, confirmed: a normal user and a cohort watcher (mentor). The other three are dropped.
* **Google sign in:** the Google Cloud console says "In production".
* **Adhkar texts and counts:** given as two pictures on 2026-12-23, transcribed in `docs/context/adhkar-texts.md`, waiting for his proofreading. No source is printed on them.
* **UI research skill** (https://aiforui.dev/skills/ui-research): read, judged safe, installed in `.claude/skills/ui-research/`.
* **Working method:** he asked the orchestrator to delegate to Sonnet 5.6 subagents at medium or high effort, by how serious the task is.

**Decided by the owner, 2026-12-24:**

* **The 3** covers only المعوذات. Ayat al Kursi is said once, so they are two items. **«سبحان الله وبحمده»** 100 is for morning and evening.
* **Three adhkar of 100** for both lists: «سبحان الله وبحمده», «الصلاة على النبي» and the tahlil. Source: his message, not the pictures.
* **They are optional** in the first version, at the very end (or the very beginning), never in the middle, with counters. They are not needed to finish the adhkar or mark the deed. Keep that as a data flag. Our reading, not said in words: the two items printed as 10 stay in the main list as normal items.
* **Tashkil** can be shown or hidden. One vocalised text per item is stored and the plain form is derived in code.
* **Quran page (#423):** prototype variant A is approved. Amounts, units and labels are data, not hard coded, and he wants decimals such as 20.5. Counts are whole numbers in the app and on the server today, so this needs a migration and belongs to the Quran spec.

## Part 2: answers per feature

### Adhkar screen (#173)

The texts, counts and his 2026-12-24 answers are in `docs/context/adhkar-texts.md`, not yet proofread. A full screen of its own. Morning and evening only. No custom dhikr in the first version. When a category is finished, one button offers to mark the matching deed, never silently. Counters stay on the phone and start fresh each werdy day. It opens from a card on Today and from the adhkar deed, with no new item in the bottom bar. An earlier plan is in `docs/design/athkar-and-print.md`; these answers win where they differ. Prototype first.

### Quran tracking (#423)

A separate screen where a person tracks pages, a surah or a juz. His answers:

* The person can log by page, by surah or by juz.
* An entry is either memorising or revising, since the same page can be both at different times.
* Logging here fills the matching deed's count for that day, after a confirm.
* A teacher sees the same screen, read only.
* It has a revision plan with daily amounts the person sets, for example memorise one page (or half a page) and revise 20 pages a day.

Not asked clearly enough the first time: how someone enters what they had memorised before using werdy. Show it in the prototype, for example ticking whole surahs or juz once. Prototype first, then a spec. On 2026-12-24 he approved variant A of the prototype (Part 1).

### View as another role (#301)

Made up accounts only, and only the owner can open it, as super admin. He wants fewer roles than the five in the issue. Confirmed: a normal user and a cohort watcher (mentor). Build the two and drop the other three.

Since only he may open it, the server must say who he is. The view itself holds sample data (`FakeCohorts::demo` already has a sample cohort), so no real record is ever opened.

### Custom deeds in a habit score (#379)

A mentor can set it on a cohort deed: yes. Reports show one score for a habit such as the rawatib, counted from werdy's own deeds, so a rawatib deed that a person writes is left out. Decided: the deed editor gets a "counts toward" list where the person picks the habit. werdy does not guess from the name.

### Printing on Android (#484) and the iPhone build (#384)

Start both. For the iPhone he accepts the costs in `docs/context/ios-install-options.md` and has no Mac. None is needed for the trial: GitHub's macOS runners are free for public repositories. The trial answers one question, whether werdy builds for iOS. Installing it still needs a tool such as Sideloadly on his PC, a free Apple ID and an iPhone.

### Second device (#495)

"Import works once" syncs together with the sign up window.

## Part 3: ready to build, no questions

**#506, Arabic counts above 100.** Confirmed, and wider than the issue says. The plural library `intl_pluralrules` 7.0.2 (`src/rules.rs:60` and `:62`) compares the whole number to 3 to 10 and 11 to 99, where Arabic uses the last two digits. So 103, 111, 117, 199 and 211 all get «عمل», in every message with plural forms. 7.0.2 is the newest version, so an update does not fix it. Fix it once in `Texts::format` (`i18n.rs`) or patch the library, not per message. First test: 103 gives «أعمال» and 117 gives «عملًا».

**#411, stale edits.** `save_deed` (`state/editor.rs:146`) writes the whole rule from the draft. Keep the rule the editor opened with, compare it to the draft, and apply only the fields the person changed to the current rule. Do the same for the duplicate starter repair. First test: open the editor, change the Friday exclusion elsewhere, save a new target, and both survive. A phone that pushes late can still win for a whole rule on the server; write that down as a known limit.

**#484, printing on Android.** Reach the webview through JNI, the way `android_store_path` (`platform.rs`) reaches the activity, and hand its print adapter to `PrintManager`. The first step is a short trial, because it is unknown whether Dioxus gives access to its webview. Needs your phone at the end.

**#495, sync the sign up window.** A new synced row plus a new migration that replaces the flat `sync_valid`. First test: finish setup on device A, fill a window day on device B, and the day counts on both.

## Part 4: what is left of the refactor (#453)

| Issue | Left | State |
| --- | --- | --- |
| #447 | Turn on `SAVE_NESTED_RECORDS` | The code that reads the new format (#483) came after 0.8.6, so do it in the release after 0.9.0, then close |
| #449 | #490, then write cohort changes once and page the flag check | Parked after #490. There were 2 cohorts when 0053 was written |
| #450 | Split `OwnerData`; split `ui/sharing.rs` | Parked until weights are settled, since both touch `OwnerData` |
| #451 | Shared SQL helpers; one path for appending changes | Parked. Nothing a person sees changes |
| #452 | Check the catalog once at startup | Parked until weights are settled |

If weights come back: merge `main` into `feature/weights`, give its three migrations newer dates, and rewrite their `sync_valid` parts for the flat function. Ship it in two releases, first reading and syncing weights with the editor hidden, then the editor. An app without weights resets a weighted deed to 1 when it edits it.

## Checked, and not checked

* Checked: every open issue and pull request, the merged pull requests behind them, and the code for the claims above. #506 was reproduced with werdy's own Arabic file in a small scratch program.
* Not checked: the wasm clippy and the browser smoke tests for #490 run only in CI. The 27 weights conflicts were counted, not read. Google Cloud and the live database were not opened.
