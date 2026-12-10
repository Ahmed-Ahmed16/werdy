# werdy landing site

The landing site at <https://werdy-app.vercel.app>: Arabic at `/`, English at `/en/`, and a Get werdy page in each language (spec #382, decision 0064). It is built with Astro as plain HTML and CSS, with no JavaScript, and it loads nothing from another host.

## Preview it on your computer

Needs Node 24 and npm. From this folder:

```sh
npm ci
npm run dev
```

Then open <http://localhost:4321/> (Arabic) or <http://localhost:4321/en/> (English). The page reloads when you save a file.

## Check it before a push

From the repo root:

```sh
cargo xtask site check
```

It installs, runs the unit tests (`npm test`), builds, and checks the result: the same keys in both text files, `lang` and `dir` on every page, a title and a description on every page, and no file from another host. CI runs the same command in its `site` job.

## Where things live

* `src/i18n/ar.json` and `src/i18n/en.json`: every word on the site. Templates read keys, never literal text. Add a key to both files.
* `src/lib/`: the release resolver (`release.mjs`, which picks the newest stable APK from the GitHub releases at build time, decision 0065) and its tests. Run them with `npm test`. The Get werdy page shows the APK, "coming soon", or a link to the releases page, whichever the resolver returns.
* `src/pages/`: one small file per route. `src/components/` and `src/layouts/` hold the markup.
* `src/styles/site.css`: layout only. Colours, type and spacing are the app's tokens from `crates/werdy-app/assets/tokens.css`, and the font and logo come from `crates/werdy-app/assets/`. Never copy a value from there.
* `vercel.json`: build settings, the Content Security Policy (which blocks scripts and other hosts), and the ignored build step that skips a Vercel build when nothing the site reads has changed.
