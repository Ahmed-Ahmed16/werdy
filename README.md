<h1 align="center"><img src="docs/readme/werdy.svg" width="760" alt="werdy · وِردي"></h1>

**A Friday deed belongs on Friday.** werdy helps you keep a daily Islamic practice, from the five prayers to a few pages of Quran. Give each deed a time and a schedule. When you look back, your report counts the days it was actually due.

**[Open werdy](https://ahmed-ahmed16.github.io/werdy/)** · **[Try the demo](https://ahmed-ahmed16.github.io/werdy/?demo)**

The demo comes with four months of sample history. Try a mark, undo it, or switch languages. Your own sheet stays separate.

## One day at a time

Tap a check for done, a half circle for partial, or a cross for missed. For a reading goal, enter the pages you finished. Today stays open while you work through it.

<p align="center">
  <a href="docs/readme/today-ar.png"><img src="docs/readme/today-ar.png" width="288" alt="Arabic Today screen. Fajr has a yellow partial mark and morning adhkar have a green check."></a>
  <a href="docs/readme/week-en.png"><img src="docs/readme/week-en.png" width="288" alt="English Week report in dark mode. Each day has a column and each of the five prayers has a row."></a>
</p>

These are two views of the same demo on the mobile web. Open either image for a closer look.

- **Read your week.** See the five prayers side by side, then open a longer period to follow changes over time.
- **Keep the context.** Add a note to a partial deed and record how much of it your excuse covers.
- **Choose your company.** Give someone your personal code or enter theirs to send a Support request. The person receiving the request chooses whether to accept.
- **Take it offline.** Open werdy once while online. You can then record deeds on this device offline or sign in to sync across devices when connected.

## Put werdy on your phone

On **iPhone**, open werdy in Safari, tap **Share**, then **Add to Home Screen**. On **Android**, open it in Chrome and choose **Install app** or **Add to Home screen** from the browser menu.

## Run it locally

werdy is written in Rust and uses Dioxus. From a checkout, install the web tools and start the app.

```sh
rustup target add wasm32-unknown-unknown
cargo install dioxus-cli --version 0.7.10 --locked
cd crates/werdy-app
dx serve --platform web
```

Open the local address printed by the server. Add `?demo` for sample records. Run `cargo test --workspace` for the tests, or `dx build --platform web` from the app crate for a static build in `target/dx/werdy-app/debug/web/public`.

[App build guide](crates/werdy-app/README.md) · [Original project plan](https://github.com/Ahmed-Ahmed16/werdy/issues/1)

## License

Copyright © 2026 Ahmed Hossam. Choose either the [Apache License 2.0](LICENSE-APACHE) or the [MIT license](LICENSE-MIT).

Unless you state otherwise, any contribution you submit for inclusion is dual licensed as above, without any additional terms.
