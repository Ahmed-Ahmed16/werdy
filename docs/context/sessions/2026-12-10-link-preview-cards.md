# 2026-12-10: link preview cards (#391)

**Asked:** make the two link preview card images for the landing site (spec #382, ticket #391), and later add the Open Graph tags and checker rule.

**Done (part 1):** two 1200 by 630 PNG cards in `landing/public/og/`: `werdy-card-ar.png` and `werdy-card-en.png` (about 68 KB each). Each has the werdy logo, one line, and the Today screenshot in that language, on Golden horizon colours, set in IBM Plex Sans Arabic. Rendered with headless Chrome from a scratchpad HTML file and reduced to 256 colours with Pillow; no script is kept in the repo.

**Drafted lines (the skeleton #385 had not merged, so these are not from the hero files yet):**
* Arabic: سجّل صلواتك وقرآنك وأذكارك كل يوم، وشاهد كيف مرّ أسبوعك.
* English: Track your daily prayers, Quran and adhkar, and see how each week went.

**Pending (part 2, after #385 merges):** rebase; Open Graph and Twitter tags on every page from the language files, absolute image URLs, `og:locale`; site checker fails on missing tags, with a test; make the card line match the hero (redo the cards if the hero line differs); check a WhatsApp preview after deploy and add a screenshot to the PR; review before merge.
