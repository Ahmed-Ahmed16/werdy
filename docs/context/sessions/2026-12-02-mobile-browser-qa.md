# Mobile browser QA, December 2, 2026

## Cold start and reload

Compared the same Werdy release with and without the translation change in [#330](https://github.com/Ahmed-Ahmed16/werdy/pull/330). Both bundles ran from local HTTP servers on one Linux host. Playwright drove WebKit with the iPhone 13 profile and Chromium with the Pixel 7 profile. Both used a 390 by 844 CSS pixel viewport, Arabic locale and Cairo time. The timer starts at navigation and stops on the first animation frame with onboarding or the bottom navigation in the document.

Each cold sample used a fresh browser context. After the service worker finished installing, the same context reloaded once. The two engines and build order alternated. The table gives medians of four observations per cell, in milliseconds. Other work shared this host. These measurements describe browser profiles, and a physical device comparison remains open.

| Browser profile | Screen | Cold before | Cold after | Immediate reload before | Immediate reload after |
| --- | --- | ---: | ---: | ---: | ---: |
| iPhone WebKit | Demo home | 2661 | 1807 | 885 | 1086 |
| iPhone WebKit | New tracker setup | 1050 | 914 | 1216 | 930 |
| Android Chromium | Demo home | 1660 | 1205 | 651 | 673 |
| Android Chromium | New tracker setup | 1416 | 901 | 486 | 774 |

Previously startup parsed four Fluent bundles. A second caller such as the demo could parse them all again. The application now initializes a language and numeral combination on demand and shares it with later callers. The cold median improved in all four cases. Immediate reloads varied by screen and engine.

A separate run kept a context for 12 returning visits per build, alternated the two local origins and excluded the first visit. Median demo startup on WebKit went from 1054 to 819 ms. On Chromium it went from 184 to 219 ms. The engines ran in separate blocks for this check. These times compare builds within an engine. They do not establish parity between physical phones.

## Interaction timing

On the build from #330, measured from the captured click event to the second animation frame. This is a rendering opportunity, not a hardware display timestamp. Each number is the median of six demo sessions per engine. All six sessions per engine reached their destination without a page error or horizontal overflow.

| Action | WebKit (ms) | Chromium (ms) |
| --- | ---: | ---: |
| Mark a deed done | 93 | 29 |
| Open Reports | 272 | 79 |
| Switch to the week | 28 | 29 |
| Open My deeds | 185 | 41 |
| Open Support | 94 | 30 |
| Open Settings | 82 | 27 |

## User journeys

* In a fresh tracker on both phones, completed the setup wizard, added a custom daily deed, marked it partially complete and recorded a linked note. After the service worker took control, stopped the web server and reloaded. Both profiles recovered the saved deed and note with no uncaught page errors.
* In the Arabic demo, visited Today, Reports, My deeds, Support and Settings on both engines, selected the five report periods, changed to English and reloaded.
* The navigation walkthrough for [#325](https://github.com/Ahmed-Ahmed16/werdy/pull/325) also exercised report shortcuts, deed search and starter sets in Arabic on mobile WebKit and in English on desktop Chromium.
* The watcher walkthrough used the Arabic demo, two cohorts, student details and the Back arrows. It exposed empty Notes content, an extra tap to open student Reports and browser Back leaving the cohort pages. Follow the fixes in [#332](https://github.com/Ahmed-Ahmed16/werdy/pull/332) and [#333](https://github.com/Ahmed-Ahmed16/werdy/pull/333).

Signing in with a real Google account, remote notifications, native installation and elapsed time on physical phones require a separate device run.
