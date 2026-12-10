<h1 align="center"><img src="docs/readme/werdy.svg" width="760" alt="werdy · وِردي"></h1>

<p align="center">
  <b>A daily sheet for your prayers, Quran and adhkar, with reports that show your week, month and year.</b><br>
  Free and open source. Arabic and English. Works offline.
</p>

<p align="center">
  <a href="https://ahmed-ahmed16.github.io/werdy/"><b>Open werdy</b></a> ·
  <a href="https://ahmed-ahmed16.github.io/werdy/?demo"><b>Try the demo</b></a> ·
  <a href="https://werdy-app.vercel.app/en/">Website</a> ·
  <a href="https://werdy-app.vercel.app/en/get/">Get werdy</a> ·
  <a href="#contributing">Contribute</a>
</p>

werdy works like a budget tracker for good deeds. Each deed has a time of day and a schedule. Every day you mark what you did, what you half did, and what you missed. The reports then show you how each prayer and each deed went over the week, the month and the year.

## Get werdy

| | Web | Android | iPhone |
| --- | --- | --- | --- |
| **Get it** | [Open the web app](https://ahmed-ahmed16.github.io/werdy/) | Use the web app for now. A stable APK is coming soon. | Use the web app from Safari |
| **Install** | Any modern browser | Chrome menu, then **Install app** | Safari, **Share**, then **Add to Home Screen** |
| **Offline** | Yes, after the first visit | Yes | Yes |
| **Updates** | On their own | On their own | On their own |

Steps for each phone are under [Install on your phone](#install-on-your-phone).

## Screens

All screenshots come from the built in demo, which fills the app with four months of sample records. No real person's data appears here.

<table>
  <tr>
    <td align="center" width="33%"><a href="docs/readme/today-en.png"><img src="docs/readme/today-en.png" width="240" alt="English Today screen. Fajr is folded as complete, La ilaha illa Allah shows 100 of 100 with a green check, and Asr on time has a green check."></a><br><sub>Today: mark each deed</sub></td>
    <td align="center" width="33%"><a href="docs/readme/today-ar.png"><img src="docs/readme/today-ar.png" width="240" alt="The same Today screen in Arabic, laid out from right to left."></a><br><sub>The same day in Arabic</sub></td>
    <td align="center" width="33%"><a href="docs/readme/reports-en.png"><img src="docs/readme/reports-en.png" width="240" alt="English Week report. A grid with one column per day and one row per prayer, mostly green checks with a few yellow partial marks. The five prayers score 94 percent."></a><br><sub>Reports: the five prayers this week</sub></td>
  </tr>
  <tr>
    <td align="center"><a href="docs/readme/reports-ar-dark.png"><img src="docs/readme/reports-ar-dark.png" width="240" alt="Arabic Week report in dark mode, with the prayer grid and a bar for each prayer."></a><br><sub>Dark mode, in Arabic</sub></td>
    <td align="center"><a href="docs/readme/deeds-en.png"><img src="docs/readme/deeds-en.png" width="240" alt="English My deeds screen with an Add deed button, a ready set card, a search field, and deeds grouped by time of day."></a><br><sub>My deeds: add, edit and schedule</sub></td>
    <td align="center"><a href="docs/readme/cohort-ar.png"><img src="docs/readme/cohort-ar.png" width="240" alt="Arabic cohort dashboard for a demo cohort of six students, with the week average, low weekly scores, who logged yesterday, and a bar for each prayer."></a><br><sub>Support: a cohort at a glance</sub></td>
  </tr>
</table>

## How to use werdy

### First run

<img src="docs/readme/first-run-en.png" width="200" align="right" alt="English first run screen, step 1 of 6: pick your Academy level, with level cards and a link to start with an empty sheet.">

The first time you open werdy it sets up your sheet in six short steps.

1. Pick your language with the button at the top.
2. Choose a ready made level to fill your sheet, or start with an empty sheet. If you only want to follow someone else, choose **I'm here to support someone**.
3. Add any extra sets you want, and any deeds of your own.
4. Set your city. werdy uses it to find Fajr, which is where your day begins. The location stays on your device.
5. Open today's sheet.

You can change every choice later from **My deeds** and **Settings**.

<br clear="right">

### Marking deeds

The **Today** screen groups your deeds by time of day, from Fajr to Night, plus Any time.

* Tap the check for **done**, the half circle for **partial**, or the cross for **missed**. Tap again to undo.
* A counted deed, such as a dhikr with a target of 100, takes a number. A reading goal takes the pages you read.
* **Done rest** marks every open deed in that time of day as done.
* A partial deed can carry a note. The note can say how much an excuse counts, and the reports take it into account.
* The arrows next to the date open earlier days, so you can fill in a day you missed. A mark added later shows a ring in the reports.
* The strip of days at the top shows your score for each day this week. Today has no score until it ends.

### Reports

The **Reports** screen looks at one period at a time: 3 days, a week, 30 days, 6 months or a year. It starts with yesterday, since today is still open.

* **Prayers** shows a grid of the five prayers, one column per day, and a score for each prayer.
* **Overview** shows how the whole sheet went over the period.
* **Deeds** gives each deed its own line.

A deed only counts on the days it is due. A deed scheduled for Fridays only counts on Fridays.

### Support and cohorts

Support lets someone you trust read your reports. They never change your sheet.

* Under **Support**, share your personal code with them, or enter theirs and send a request.
* Nothing is shared until the person receiving the request accepts it.
* A teacher can run a **cohort**: a group of students with a dashboard of the week average, who logged yesterday, and a score for each prayer. The teacher can also add a deed to the whole cohort.
* You can make a new code at any time. The old one stops working at once.

Support needs an account, so sign in first.

### Sign in and sync

werdy keeps your records on your device and works offline. To back them up and use them on more than one device, open **Settings** and choose **Sign in with Google**. werdy then syncs whenever you are online.

## Install on your phone

### iPhone and iPad

1. Open [werdy](https://ahmed-ahmed16.github.io/werdy/) in **Safari**.
2. Tap **Share**, then **Add to Home Screen**, then **Add**.
3. Open werdy from the new icon on your home screen.

From the home screen werdy runs full screen, works offline, and can send reminders. iPhone only allows reminders from a web app that is on the home screen.

There is no App Store version. [iPhone install options](docs/context/ios-install-options.md) explains why, and what a native iPhone build would need.

### Android

1. Open [werdy](https://ahmed-ahmed16.github.io/werdy/) in **Chrome**.
2. Open the browser menu and choose **Install app** or **Add to Home screen**.

A stable Android app (APK) is coming soon. When it is ready it will be on [GitHub Releases](https://github.com/Ahmed-Ahmed16/werdy/releases), and later on Google Play.

### Computer

Open [werdy](https://ahmed-ahmed16.github.io/werdy/) in Chrome, Edge or Safari. Chrome and Edge also offer an install button in the address bar.

## Privacy

Your records stay on your device until you sign in. After that they sync to werdy's own database, and only the people you accept through Support can read your reports. Read the [privacy policy](https://ahmed-ahmed16.github.io/werdy/privacy.html) for the details.

## Contributing

werdy is written in Rust with [Dioxus](https://dioxuslabs.com/), and it syncs through Supabase. Contributions are welcome.

* Start with [AGENTS.md](AGENTS.md). It holds the rules for this repo: tests come with every change, every number on screen comes from a tested function, and how prose is written.
* Look at the [open issues](https://github.com/Ahmed-Ahmed16/werdy/issues), or open one before a large change.
* [docs/decisions.md](docs/decisions.md) lists the decisions already made, and why.

<details>
<summary>Run werdy locally</summary>

From a checkout, install the web tools and start the app.

```sh
rustup target add wasm32-unknown-unknown
cargo install dioxus-cli --version 0.7.10 --locked
cd crates/werdy-app
dx serve --platform web
```

Open the local address the server prints. Add `?demo` for sample records. Run `cargo test --workspace` for the tests, or `dx build --platform web` from the app crate for a static build in `target/dx/werdy-app/debug/web/public`.

[App build guide](crates/werdy-app/README.md) · [Original project plan](https://github.com/Ahmed-Ahmed16/werdy/issues/1)

</details>

## Thanks

werdy grew out of daily use of the Werd app, and it learns from how that app works for the people who use it. werdy is a separate project: it shares no code, images or text with Werd.

## License

Copyright © 2026 Ahmed Hossam. Choose either the [Apache License 2.0](LICENSE-APACHE) or the [MIT license](LICENSE-MIT).

Unless you state otherwise, any contribution you submit for inclusion is dual licensed as above, without any additional terms.
