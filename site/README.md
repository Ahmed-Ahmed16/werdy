# Download page

The page at https://ahmed-ahmed16.github.io/werdy/get/ that sends people to the right install for their phone. It is plain HTML, CSS and JavaScript with no build tool and no libraries.

| File | Holds |
| --- | --- |
| `index.html` | The page, with English text as the fallback when JavaScript is off |
| `site.js` | Arabic and English strings, the language toggle, the platform hint, and the two settings below |
| `site.css` | Layout; colours, type and spacing come from the app's `tokens.css` |

## Two settings in `site.js`

* `RELEASE.apkUrl`: set it to the APK address when there is a stable Android release. Until then the Android card says the app is coming soon.
* `SITE.movedTo`: set it to a full `https` address when werdy gets its own website. The page then sends every visitor there, so old links keep working.

## How it is built and deployed

`scripts/build-site.ps1 -OutDir <folder>` copies the page together with the app's `tokens.css`, fonts and icons, and the screenshots in `docs/readme/`. The repo keeps one copy of each.

In `.github/workflows/ci.yml` the `webkit` job builds the page into `get/` inside the web app's Pages folder, after `scripts/prepare-pages.ps1`. That order keeps the page out of the service worker's precache, so a change to this page never changes the app's version or makes installed apps download an update. The same step fails the build if `/werdy/get/` ever shows up in the precache. The page then deploys with the app on every push to `main`.

The page sits inside the app's service worker scope. Online it loads from the network as usual. Offline, a visitor who has the app installed sees the app instead of this page, which is harmless.

To preview it, build it into a folder and serve that folder with any static server:

```powershell
./scripts/build-site.ps1 -OutDir ../site-preview
```
