# iPhone install options

Research for the owner, 2026-12-10. It compares the ways to get werdy onto an iPhone today, and what a native iPhone build (an IPA) would take. No IPA was built for this note.

**Summary.** The home screen web app is the iPhone path today. It needs no Mac, no Apple account and no money, it works offline, and it can send reminders. A sideloaded IPA is possible in principle, but it needs a Mac with Xcode to build, an Apple ID to sign, and a refresh every 7 days on a free account. It would also lose web push, and Google sign in would need new native work. It is not worth doing now.

## 1. Home screen web app (works today)

How a person installs it:

1. Open https://ahmed-ahmed16.github.io/werdy/ in Safari.
2. Tap **Share**, then **Add to Home Screen**.
3. Open werdy from the new icon.

What it gives:

* Full screen, with its own icon, like an installed app.
* Offline use after the first visit, through the service worker.
* Updates on their own when the device is online. No store review, no expiry.
* Reminders through web push. Since iOS and iPadOS 16.4, Safari allows web push for web apps on the home screen, not for a page in a normal Safari tab ([WebKit, 2023-02-16](https://webkit.org/blog/13878/web-push-for-web-apps-on-ios-and-ipados/)). The permission prompt must follow a tap, and no Apple developer membership is needed. werdy already tells iPhone users to add it to the home screen before turning on reminders (`reminders-push-iphone` in `locales/en/reminders.ftl`).

Limits:

* It must be installed from Safari (other iPhone browsers also offer **Add to Home Screen** on recent iOS, but Safari is the path werdy documents).
* People do not look for apps outside the App Store, so the README and the download site have to explain the steps.

## 2. Sideloading an IPA

An IPA is the file an iPhone app ships in. Outside the App Store, a person installs it with a sideloading tool that signs it with their own Apple ID.

| Tool | How it works | Limits found |
| --- | --- | --- |
| [AltStore Classic](https://altstore.io/) | Installs through AltServer on a Mac (macOS 11+) or Windows PC (Windows 10+) | Apps expire after 7 days and must be refreshed; at most 3 apps ([AltStore FAQ](https://faq.altstore.io/altstore-pal-v.-altstore-classic.md)) |
| [SideStore](https://sidestore.io/) | A computer only for the first install; after that it refreshes on the phone over Wi-Fi, with the LocalDevVPN app turned on ([prerequisites](https://docs.sidestore.io/docs/installation/prerequisites)) | iOS 15 or later, an Apple Account, Wi-Fi. Signed with a free Apple ID, so the same Apple limits apply (below) |
| [Sideloadly](https://sideloadly.io/) | A desktop tool for Windows 7+ and macOS 10.12+ | With a free account, apps last 7 days; it can refresh them automatically |

Apple's limits for a free Apple account ([Apple, developer account overview](https://developer.apple.com/help/account/basics/about-your-developer-account)): up to 10 App IDs and 3 devices, each expiring after 7 days, and up to 3 apps per device. Provisioning profiles expire 7 days after they are issued. So a free sideload stops opening after a week unless it is refreshed.

A paid [Apple Developer Program](https://developer.apple.com/programs/) membership costs 99 USD a year. Sideloadly says a paid account extends an app to a year; Apple's own pages read for this note did not confirm that figure, so treat it as ___ (unverified). With a paid account the better route is TestFlight or the App Store anyway.

### EU, Japan and Brazil: alternative stores

* [AltStore PAL](https://altstore.io/) is an alternative app store for the European Union, Japan and Brazil. Apps there do not expire, have no install limit, and need no computer ([AltStore FAQ](https://faq.altstore.io/altstore-pal-v.-altstore-classic.md)).
* A developer who lists an app on AltStore PAL needs a paid Apple developer account and must still send the app to Apple for notarization ([AltStore PAL for developers](https://faq.altstore.io/developers/distribute-with-altstore-pal)). The developer does not have to live in those regions.
* Apple's EU page ([DMA and apps in the EU](https://developer.apple.com/support/dma-and-apps-in-the-eu/)) describes notarization as a baseline review for every app, and lets a developer distribute through alternative marketplaces or from their own website (Web Distribution, which needs Apple's approval and meets one of several eligibility criteria). The Core Technology Fee was replaced by the Core Technology Commission, 5% on digital sales outside the App Store. werdy is free and sells nothing, so that commission would not apply.

So an alternative store does not remove the cost: it still needs the 99 USD membership and Apple's notarization review.

## 3. What an IPA build of werdy would need

werdy is a Rust app built with Dioxus 0.7. On Android it runs in a system web view; an iPhone build would do the same in WKWebView.

* **A Mac with Xcode.** The [Dioxus mobile guide](https://dioxuslabs.com/learn/0.7/guides/platforms/mobile) lists Xcode and the Rust targets `aarch64-apple-ios` and `aarch64-apple-ios-sim`, and uses `dx serve --ios` for the simulator. The [Dioxus bundling tutorial](https://dioxuslabs.com/learn/0.7/tutorial/bundle) lists an iOS `.app` as the package type and says testing on iOS needs macOS, Xcode and an Apple developer account. GitHub's standard macOS runners are free for public repositories ([GitHub billing](https://docs.github.com/en/billing/managing-billing-for-your-products/managing-billing-for-github-actions/about-billing-for-github-actions)), so CI could build without the owner owning a Mac. Whether `dx bundle` makes an `.ipa` directly, or the `.app` must be packed into one by hand, is ___ (the Dioxus docs read for this note do not say).
* **Signing.** The Dioxus tutorial says mobile apps must be signed, and that Dioxus has no built in tool for it. For sideloading, the person's own tool (AltStore, SideStore, Sideloadly) signs the IPA with their Apple ID. For TestFlight, the App Store or AltStore PAL, the owner needs the paid membership, a certificate and a provisioning profile, set up in Xcode or App Store Connect.
* **Reminders.** Web push works only for a home screen web app. Inside a native app's WKWebView it does not, so reminders would need Apple Push Notification service, a server side sender for it, and the paid membership. This is new work, not a port.
* **Google sign in.** Android needed its own sign in flow and token exchange with Supabase (see `docs/context/account-sync.md`). iPhone would need the same kind of native flow, with its own OAuth client and redirect. This is also new work.
* **Testing.** Every UI change would need checking in a second native shell, on top of iOS Safari, which AGENTS.md rule 7 already requires.
* **Users.** Each person would install a sideloading tool, sign in with an Apple ID, and refresh every 7 days. That is more steps than **Add to Home Screen**, for an app that does less (no reminders until APNs is built).

## 4. Is it realistic now?

No. The web app already covers what a sideloaded IPA would give, and does more: it never expires, it updates itself, and it sends reminders. An IPA would cost a build pipeline on macOS, new work for push and sign in, and a worse install for users.

Worth revisiting when one of these happens:

* The owner wants werdy in the App Store. Then the 99 USD membership pays for TestFlight, the App Store and APNs at once, and the IPA work above becomes part of that ticket.
* iPhone users report something the home screen app cannot do.

Until then, the README and the download site send iPhone users to **Add to Home Screen**.

## Unknowns

* ___ Whether `dx bundle --platform ios` (Dioxus 0.7.10) produces an `.ipa` or only an `.app`.
* ___ How long an app signed with a paid account lasts when sideloaded (Sideloadly says a year; not confirmed on Apple's pages).
* ___ The weekly App ID limit as AltStore and SideStore apply it (Apple's page says 10 App IDs that expire after 7 days).
