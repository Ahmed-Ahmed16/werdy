# 2026-12-23: plan for every open issue

## Asked

Plan all open issues that nothing outside our hands blocks, and prepare them so the owner can answer questions, get interviewed and do his own checks when he is home. Implementation starts after that. No code, issue or pull request was changed in this session.

## Found

35 issues and 3 pull requests are open. Many issues are already built and only need closing.

* The weights feature (#224, #225, #227, #228, #230) is fully built and reviewed. It sits on `feature/weights`, held since 2026-12-10. A trial merge into `main` conflicts in 27 files.
* Import (#498), streaks (#426) and cohorts (#215, through spec #222) have all their tickets closed.
* Most of the refactor issues (#442 to #452) are done. The table in part 5 lists what is left.
* `main` has 28 commits that are in no release. Import, the three month window and the push reminder fix are among them. The newest stable Android release is 0.8.1.

## Part 1: quick yes or no

Say "yes to all" or name the exceptions.

| # | Proposal | Why |
| --- | --- | --- |
| A1 | Close #498, #426, #216, #215 | All tickets are done and merged |
| A2 | Close pull request #487 (Excel and CSV import) without merging, then close #171 | Import through the AI prompt (0075) replaced it three days later. It conflicts with `main`, and spec #498 puts reading Excel and CSV out of scope |
| A3 | Close #105, #214 and #221 when weights go live | They are the question, the request and the spec for the same feature |
| A4 | Close #442, #443, #445, #448 | The costly parts are fixed. What is left is small, and part 5 says what it is |
| A5 | Close #218 (notes on Missed deeds) as `wontfix` | You were leaning no on 2026-12-11 |
| A6 | Leave #243 (more marks per prayer) parked | You parked it on 2026-12-11 |
| A7 | Release 0.9.0 from `main` before the new features | Android users get import and the reminder fix now, and later steps below need a release first |

## Part 2: only you can do these

1. **Pull request #516** (import works once): green and ready to merge. Look at the screenshots and say yes.
2. **Pull request #490** (a student whose numbers failed is listed, not dropped): it conflicts with `main` and lacks a render test. An agent fixes both, then you look at the row in Arabic and English.
3. **Google sign in mode** (#422): in the Google Cloud console, check that the consent screen is "In production" and not "Testing". In Testing, only listed test users can sign in, which would stop the 10 to 20 Quran students.
4. **Reminders** (#520): on your phone, set the battery use of Chrome to unrestricted and take it off any sleeping apps list. The server sends on time, so what is still late after that fix is likely the phone. Tell us if any reminder is late or missing after 2026-12-22.
5. **Adhkar texts** (#173): the morning and evening texts, the count of each and the source you trust. No agent will write these from memory.
6. **An Android phone** for #484 (printing) and **an iPhone** for #384 (IPA), when those builds exist.
7. Optional: add the repository variable `SUPABASE_PROJECT_REF`. A fallback works until then.

## Part 3: interview

Each question has a recommended answer. "Take your recommendations" is a valid reply for a whole topic.

### Weights go live (#221, #224, #225, #227, #228, #230)

1. **Do you still want weights?** They were asked for before streaks and cohorts existed. Recommended: yes. They are built, and with every weight at 1 the scores stay the same.
2. **One release or two?** An app version without weights that edits a weighted deed sets its weight back to 1. Recommended: two. The first release reads, keeps and syncs weights but hides the editor. The second shows the editor, once people have updated.
3. **Accept the known limit for students who leave a cohort?** A weight a mentor set stays locked for them until a mentor of a later cohort releases it. Recommended: accept for now and file an issue.

### Adhkar screen (#173)

1. **Which categories first?** Recommended: morning and evening only. Sleep comes later.
2. **What happens when a category is finished?** Recommended: offer one button that marks the matching deed, and never mark it silently.
3. **Can people add their own dhikr in the first version?** Recommended: no. Presets and counters first, custom dhikr as the second ticket.
4. **Does counter progress sync between devices?** Recommended: no. It stays on the phone and starts fresh each werdy day. The deed mark syncs as usual.
5. **Where does it open from?** Recommended: a card on Today, and a tap on the adhkar deed itself. No new item in the bottom bar.

### Quran tracking (#423)

1. **What is the unit?** Recommended: the page, on the 604 page Madani mushaf, with surah and juz worked out from pages.
2. **What does a page record?** Recommended: memorised or not, and the last day it was revised. No quality grade at first.
3. **How does someone enter what they already know?** Recommended: tick whole surahs or juz once at the start.
4. **How does it feed the daily deeds?** Recommended: logging pages here fills the matching deed's count for that day, after a confirm.
5. **What does the teacher see?** Recommended: the same map, read only.
6. **Should werdy suggest what to revise?** Recommended: show the pages not revised for the longest time, with no fixed plan.

### View as another role (#301)

1. **Real accounts or made up ones?** Recommended: made up only. The demo already has a sample cohort (`FakeCohorts::demo`), so each role can be a demo version. Nobody's real record is opened, and there is no admin right on the server to protect.
2. **Is it fine if anyone can open it?** Recommended: yes, since it holds only sample data. If not, it needs a server role and its own security review.
3. **Which roles?** Recommended: the five in the issue.

### Custom deeds in a habit score (#379)

1. **Picker or matching by name?** Recommended: a "counts toward" picker in the deed editor, off by default. Names differ too much to guess.
2. **Can a mentor set it on a cohort deed?** Recommended: yes, like the other fields of that deed.

### Quran students and their teachers (#422, part 2)

Part 1 (the simpler first run and the Quran students set) is merged.

1. **Add a "send this to your teacher" message** with the link and the steps, shared from the phone? Recommended: yes. No email reaches the teacher today, so a request goes unseen until they open werdy.
2. **Push a notification when a request arrives?** Recommended: later. It only helps a teacher who already has werdy.

### iPhone IPA (#384)

1. **Still wanted, knowing the cost?** With a free Apple ID it stops opening after 7 days unless refreshed, it loses web push reminders, and Google sign in needs new native work (`docs/context/ios-install-options.md`). Recommended: one short trial in CI on a macOS runner to learn whether werdy builds for iOS, then decide. Keep the home screen web app as the main path.

### Second device (#495)

1. **Should "import works once" also sync, with the sign up window?** Recommended: yes. Today a second device can offer one more import.

## Part 4: ready to build, no questions

**#506, Arabic counts above 100.** Confirmed, and wider than the issue says. The plural library `intl_pluralrules` 7.0.2 (`src/rules.rs:60` and `:62`) compares the whole number to 3 to 10 and 11 to 99, where Arabic uses the last two digits. So 103, 111, 117, 199 and 211 all get «عمل», in every message with plural forms. 7.0.2 is the newest version, so an update does not fix it. Fix it once in `Texts::format` (`i18n.rs`) or patch the library, not per message. First test: 103 gives «أعمال» and 117 gives «عملًا».

**#411, stale edits.** `save_deed` (`state/editor.rs:146`) writes the whole rule from the draft. Keep the rule the editor opened with, compare it to the draft, and apply only the fields the person changed to the current rule. Do the same for the duplicate starter repair. First test: open the editor, change the Friday exclusion elsewhere, save a new target, and both survive. A phone that pushes late can still win for a whole rule on the server; write that down as a known limit.

**#484, printing on Android.** Reach the webview through JNI, the way `android_store_path` (`platform.rs`) reaches the activity, and hand its print adapter to `PrintManager`. The first step is a short trial, because it is unknown whether Dioxus gives access to its webview. Needs your phone at the end.

**#495, sync the sign up window.** A new synced row plus a new migration that replaces the flat `sync_valid`. First test: finish setup on device A, fill a window day on device B, and the day counts on both.

## Part 5: what is left of the refactor (#453)

| Issue | Left | Proposal |
| --- | --- | --- |
| #442 | Only the repository variable | Close |
| #443 | Flame colours written twice in CSS; the clean fix needs iOS Safari 17.5 | Close |
| #445 | Project only the rows a page changed | Close, reopen if sync feels slow |
| #447 | Turn on `SAVE_NESTED_RECORDS` | The code that reads the new format (#483) came after 0.8.6. Release 0.9.0 first, turn it on in the release after, then close |
| #448 | Split the single `AppState` signal | Close. Numbers are now built once per change (#461), so the gain is small and the change is large |
| #449 | Write cohort changes once; page the flag check | Keep open for later. There were 2 cohorts when 0053 was written |
| #450 | Split `OwnerData`; split `ui/sharing.rs` (1,401 lines) | Build after weights, since both touch `OwnerData` |
| #451 | Shared SQL helpers; one path for appending changes | Build last. It touches security functions and changes nothing a person sees |
| #452 | Check the catalog once at startup, so about 40 call sites lose their error path | Build after weights |

## Part 6: order

Each step is its own pull request with tests, green CI and the review from `CLAUDE.md`. Changes with SQL go one at a time, because each one replaces `sync_valid`.

1. **Finish what is open:** #516, #490, #506, #411. Then release 0.9.0.
2. **Sync window:** #495.
3. **Weights, hidden:** merge `main` into `feature/weights`, rename its three migrations to newer dates, and rewrite their `sync_valid` parts for the flat function that replaced the old chain. #411 goes first because it changes the same save path. Release.
4. **Features, side by side:** #173 adhkar, #301 roles, #379 habit picker, #422 teacher message, #484 printing. Each gets a short spec from your answers first.
5. **Weights, visible,** once people have updated. Turn on `SAVE_NESTED_RECORDS` here too.
6. **Quran tracking (#423):** the largest one. It gets its own spec and a prototype to look at before any code.
7. **Tidy:** #450, #452, #451. The iPhone trial (#384) can run at any point.

## Checked, and not checked

* Checked: every open issue and pull request, the merged pull requests behind them, and the code for the claims above. #506 was reproduced with werdy's own Arabic file in a small scratch program.
* Not checked: the test suite was not run, since nothing changed. The 27 weights conflicts were counted, not read. Google Cloud and the live database were not opened.

## Pending

The owner's answers to parts 1 and 3 and his checks in part 2. Then record the decisions, write the specs and start at step 1.
