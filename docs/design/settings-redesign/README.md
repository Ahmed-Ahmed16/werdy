# Settings redesign: brief for implementation

The owner approved this direction on 2026-12-01. The mockups in this folder are the design: twelve phone screens, in Arabic, in the dark theme, drawn with the colours of `docs/design/tokens.md`. Open any `.dc.html` file in a browser to see it (they need the canvas runtime for full rendering, but the markup and inline styles read fine as plain HTML). They are a picture of the target, not code to copy: build the screens in Dioxus with the existing classes and tokens.

Background and what was found: `docs/context/sessions/2026-12-01-settings-redesign.md`. The quick fix that lands first is PR #289 (button classes, section icons, the shared `LineIcon` set in `crates/werdy-app/src/ui/icons.rs`).

## The problem

Settings is one long scroll reached only through My deeds. The Support part shows six blocks (`SupportCard`, `FlagWarningSettings`, `RedeemCard`, `SharingSection` with share code, watchers, enter code, two request fieldsets, requests for you, people I support) that are really two features, read only sharing and cohort Support, each in two directions. The same request is offered twice, and the owner himself could not tell what to press.

## The target, screen by screen

| File | Screen | What it does |
| --- | --- | --- |
| `Main.dc.html` | Bottom bar | Five items, each an icon with a short word under it: Today (sheet with a pen), Reports (bar chart), My deeds (checklist), Support (people, for every signed in user), Settings (gear). Settings leaves My deeds. The rail on wide screens gets the same icons. The Support item shows a count badge when a request waits for an answer |
| `Settings.dc.html` | Settings home | A short list of rows grouped under App and Account. Each row has an icon, a title, a one line summary of the current value, and a chevron, and opens its own page. There is no Support row: Support lives only in the bottom bar |
| `SupportMe.dc.html` | Support: Following me | Two tabs at the top: Following me, I follow. Requests waiting for my answer sit on top with Accept and Decline. Then the people who follow me, each with a label (view only, or cohort Support with the cohort name). Then requests I sent that wait, with Cancel. One primary button: Add someone to follow me. Tapping a person opens what they can do and how to end it |
| `SupportThem.dc.html` | Support: I follow | Cohorts I support (each opens its Support dashboard) and people whose records I read (opens the read only view). One primary button: Follow someone or join a cohort |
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

## Settled with the owner (2026-12-01)

All of these were settled in a question round with the owner on 2026-12-01. They replace the open points and anything above that disagrees. The mockups in this folder were redrawn to match (screens 2 to 6, and the new 14 and 15).

### One personal code

* **One code per person.** Each signed in user has exactly one personal code, ten base32 characters, shown with a QR in the Share my code sheet (`AddSheet.dc.html`). It does not expire and works any number of times. A "Make a new code" button retires a leaked code at once; people already linked stay linked.
* **A code only sends a request.** Entering someone's code never grants access by itself. It sends a request that the code owner accepts or declines. Nothing is shared before the accept.
* **The follower chooses, the mentor is in control.** The person who enters the code (or accepts an email invite) picks what the link is: view their records, support them in one of my cohorts (with the cohort picked), or add them as a co mentor of one of my cohorts. The last two show only for someone who runs a cohort. The code owner only accepts or declines; they cannot change the access or the cohort.
* **Email works the same way.** A request by Google email carries the same choice, made by the follower.
* **Co mentors.** A mentor adds a co mentor by entering that person's personal code and choosing "add as co mentor". Cohort invite codes go away.
* **Old codes are dropped.** The migration deletes every unused share code and cohort invite code, so old and new codes never conflict. Links that already exist (shares, cohort students, cohort watchers) stay.
* **Server first.** The server change is its own pull request with SQL tests that fail before the change and pass after, merged only after the owner reads it (a migration deploys live on merge). The Support screens come after it.

### Support

* **Support is for everyone.** Plain Support is a friend or family member who follows your records; a cohort is the formal version for an academy. The Support tab shows for every signed in user, with the tabs Following me and I follow. Cohorts I run appear inside I follow and open the dashboard.
* **Signed out.** The Support tab still shows, with a short explanation and the Google sign in button (`SupportSignedOut.dc.html`).
* **Badge.** The Support item in the bottom bar counts only requests waiting for my answer, not requests I sent.
* **Default tab.** Following me when a request waits for my answer, otherwise I follow.
* **Ending a link.** A student can leave a cohort, but cannot remove the mentor and cannot change the access. A view only follower can be removed. The mentor can open a student's record, move them to another cohort they run, change them to view only, or end it (`PersonSheet.dc.html`). Ending always asks for a short confirm.
* **Flag warnings.** The switch moves to Notifications and shows only for someone in a cohort.
* **Cohort creation** stays on the Support dashboard; this redesign does not touch it.

### Settings and the rest

* **No Support row** on the Settings home. Rows: Notifications, Language and theme, Location and date, Install (only while not installed), Account, About.
* **About** shows the version and opens What's new.
* **My deeds** keeps "Add from a ready set" and loses "City and Fajr"; location lives only in Location and date.
* **Signed out Account row** reads "Not signed in"; its page shows the Google sign in button.
* **Wide screens** use the same push navigation as phones for now.
* **Back.** Each Settings page has a back arrow, and the phone or browser Back button returns to the Settings list.
* **Notifications** keeps the 0, 5, 10, 15 and 30 minute delay choices per prayer.
* **Sync now.** The Account row shows once manual sync (#291) is on `main`, wired to `sync_now`, disabled while syncing, with the last sync time under it.
* **What's new.** The release that ships this is 0.6.0, not an addition to 0.5.0. It keeps the 0.5.0 notes visible, since people have had less than a day to read them.

## Suggested tickets, in order

1. Icon bottom bar and rail with a Settings item; Settings leaves My deeds (`rail.rs`, `state.rs` screen routing, `settings_back_to_deeds`).
2. Settings home as a list of rows, with one sub screen per row (new `Screen` variants or a settings sub route). Move the existing sections into their pages unchanged first.
3. Language and theme, Location and date, Account, Install pages in the new layout.
4. Notifications page, with the flag warnings switch moved in.
5. Server: one personal code per person, requests on redeem with the follower's choice, co mentors by code, old codes dropped. Migration and SQL tests, reviewed by the owner before merge.
6. Support tab with Following me and I follow, for every signed in user, with the request badge and the signed out state.
7. Share my code and Follow someone sheets and the person sheet, replacing `SupportCard`, `RedeemCard` and the request fieldsets.
8. Remove the old sections once nothing uses them, and their unused strings in both `locales/ar` and `locales/en`.

Each ticket: tests first (the repo rule), Arabic and English strings, right to left checked, 44 px touch targets, no hard coded colours (tokens only), and the guard test `every_settings_button_and_text_field_has_a_style_class` kept green.

## After the redesign: What's new

`WhatsNew.dc.html` is the target for the What's new card on the sheet. Each change is one short title with an icon, grouped under a feature heading. Tapping a title shows one or two sentences more; the first item starts open. Older versions fold into one row each. Existing entries get rewritten shorter in both languages, and the 0.5.0 saving note is dropped. The settings redesign becomes the first item of the release that ships it. The version for that entry is the owner's call: 0.5.0 is already live, so a new item there would not reach people who closed the 0.5.0 card.
