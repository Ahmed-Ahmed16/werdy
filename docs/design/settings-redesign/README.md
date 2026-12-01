# Settings redesign: brief for implementation

The owner approved this direction on 2026-12-01. The mockups in this folder are the design: twelve phone screens, in Arabic, in the dark theme, drawn with the colours of `docs/design/tokens.md`. Open any `.dc.html` file in a browser to see it (they need the canvas runtime for full rendering, but the markup and inline styles read fine as plain HTML). They are a picture of the target, not code to copy: build the screens in Dioxus with the existing classes and tokens.

Background and what was found: `docs/context/sessions/2026-12-01-settings-redesign.md`. The quick fix that lands first is PR #289 (button classes, section icons, the shared `LineIcon` set in `crates/werdy-app/src/ui/icons.rs`).

## The problem

Settings is one long scroll reached only through My deeds. The Support part shows six blocks (`SupportCard`, `FlagWarningSettings`, `RedeemCard`, `SharingSection` with share code, watchers, enter code, two request fieldsets, requests for you, people I support) that are really two features, read only sharing and cohort Support, each in two directions. The same request is offered twice, and the owner himself could not tell what to press.

## The target, screen by screen

| File | Screen | What it does |
| --- | --- | --- |
| `Main.dc.html` | Bottom bar | Five items, each an icon with a short word under it: Today (sheet with a pen), Reports (bar chart), My deeds (checklist), Support (people, only when the user has Support), Settings (gear). Settings leaves My deeds. The rail on wide screens gets the same icons |
| `Settings.dc.html` | Settings home | A short list of rows grouped under People, App and Account. Each row has an icon, a title, a one line summary of the current value, and a chevron, and opens its own page. The Support row shows a count badge when a request waits for an answer |
| `SupportMe.dc.html` | Support: Following me | Two tabs at the top: Following me, I follow. Requests waiting for my answer sit on top with Accept and Decline. Then the people who follow me, each with a label (view only, or cohort Support with the cohort name). Then requests I sent that wait, with Cancel. One primary button: Add someone to follow me. Tapping a person opens what they can do and how to end it |
| `SupportThem.dc.html` | Support: I follow | Cohorts I support (opens the Support dashboard) and people whose records I read (opens the read only view). One primary button: Follow someone or join a cohort |
| `AddSheet.dc.html` | Add someone (sheet) | Step 1: what can they do, view only or cohort Support, each with a one line explanation. Step 2: how to invite, by Google email, or show my share code and QR |
| `JoinSheet.dc.html` | Follow or join (sheet) | One code field for a share code or a cohort invite code, then "or ask by email" with a choice of view their records or be their cohort Support |
| `Notifications.dc.html` | Notifications | This device's reminder switch, one row per prayer with its delay and switch, and the flag warnings switch (moved out of Support). A single deed's reminder stays in the deed editor |
| `Appearance.dc.html` | Language and theme | Three cards, each a row of big buttons: language, digits, theme |
| `Location.dc.html` | Location and date | City row and prayer method row (both open the existing city picker), and a plus and minus stepper for the Hijri offset with a live preview of today's Hijri date |
| `Account.dc.html` | Account | Email, last sync, sign out, and delete account apart at the bottom in the danger colour |
| `Install.dc.html` | Install (Chrome, Edge, Android) | What installing gives, and one Install button that opens the browser prompt. The Settings row only shows while werdy is not installed, as today |
| `InstallIphone.dc.html` | Install (iPhone) | Safari has no prompt, so three numbered steps with the Safari icons |

## Decisions already made

* Bottom bar items carry an icon and a short word, not icons alone (new users and screen readers).
* Support is split by direction, not by feature. View only and cohort Support become a label on each person.
* The flag warnings switch moves to Notifications.
* No behaviour changes on the server. This is a UI rework over the existing requests in `crate::account::sharing` and `crate::account::cohort`.

## Open points to settle with the owner before building them

* **One code field.** Share codes and cohort invite codes are both ten base32 characters, so the app cannot tell them apart by shape. Default proposal: try the code as a share code first, then as an invite code, with no server change. The other option is a prefix on new invite codes, which needs a migration. Ask the owner.
* **Sync now.** The Account mockup shows a "Sync now" row. No manual sync action was found in `crates/werdy-app/src/account`. Drop the row unless one exists.
* **Where Support lives for a student with no Support.** Today the Support tab only shows for someone with a cohort. Check with the owner whether Following me and I follow stay inside Settings for everyone, with the Support tab only for cohort mentors.

## Suggested tickets, in order

1. Icon bottom bar and rail with a Settings item; Settings leaves My deeds (`rail.rs`, `state.rs` screen routing, `settings_back_to_deeds`).
2. Settings home as a list of rows, with one sub screen per row (new `Screen` variants or a settings sub route). Move the existing sections into their pages unchanged first.
3. Language and theme, Location and date, Account, Install pages in the new layout.
4. Notifications page, with the flag warnings switch moved in.
5. Support page with the two tabs, built from the existing sharing and cohort data.
6. Add someone sheet and Follow or join sheet, replacing `SupportCard`, `RedeemCard` and the request fieldsets.
7. Remove the old sections once nothing uses them, and their unused strings in both `locales/ar` and `locales/en`.

Each ticket: tests first (the repo rule), Arabic and English strings, right to left checked, 44 px touch targets, no hard coded colours (tokens only), and the guard test `every_settings_button_and_text_field_has_a_style_class` kept green.

## After the redesign: What's new

`WhatsNew.dc.html` is the target for the What's new card on the sheet. Each change is one short title with an icon, grouped under a feature heading. Tapping a title shows one or two sentences more; the first item starts open. Older versions fold into one row each. Existing entries get rewritten shorter in both languages, and the 0.5.0 saving note is dropped. The settings redesign becomes the first item of the release that ships it. The version for that entry is the owner's call: 0.5.0 is already live, so a new item there would not reach people who closed the 0.5.0 card.
