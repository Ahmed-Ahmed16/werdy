# Design tokens

The single source for werdy's look (ADR 0024). Every screen uses these names, never raw values. Light and dark share the same names; a theme is just a different column. Values are taken from the v1 design canvas (ADR 0005). Change a value here first, then in the design and the code.

**See it:** the "Design sheet: tokens and components" frame on the design canvas, https://claude.ai/artifact/WmyN8xF2sjWMGV4AJYTk5y, shows every swatch in light and dark, the font and weights, the type scale, spacing, radii, touch sizes, breakpoints and the core components. If this file and the sheet disagree, this file wins and the sheet is updated.

UI text is not a token: it lives in Fluent files per language and feature, `locales/<lang>/<feature>.ftl` (ADR 0025).

## Colour

| Token | Light | Dark | Used for |
| --- | --- | --- | --- |
| `bg` | `#F7F3E6` | `#101318` | Page background (warm light gold in light, deep slate in dark) |
| `surface` | `#FBFDFF` | `#181C22` | Cards, deed rows, bars |
| `surface-muted` | `#E6F2FA` | `#212730` | Idle mark buttons, steppers |
| `track` | `#DAEBF7` | `#272F39` | Segmented controls, progress tracks |
| `border` | `#E2D7B9` | `#353632` | Card borders |
| `border-strong` | `#C5B68C` | `#544E3D` | Inputs, outline buttons |
| `text` | `#182633` | `#CED4DB` | Main text |
| `text-muted` | `#4A5B69` | `#969FA9` | Secondary text (passes 4.5 to 1 on `surface`) |
| `primary` | `#135D87` | `#DFBD72` | Primary buttons, links, active tab |
| `primary-soft` | `#F6EED6` | `#2A251B` | Folded done slots, info notes |
| `on-primary` | `#FFFFFF` | `#171308` | Text on `primary` |
| `mark-done` | `#1E7A4C` | `#4FB582` | Done mark, good days |
| `on-mark-done` | `#FFFFFF` | `#08140D` | Check icon on Done |
| `mark-partial` | `#E9A92E` | `#F0B64D` | Partial mark, middle days |
| `on-mark-partial` | `#3B2A00` | `#2A1D00` | Half circle icon on Partial |
| `mark-missed` | `#C2413A` | `#E5736A` | Missed mark, low days |
| `on-mark-missed` | `#FFFFFF` | `#1C0705` | Cross icon on Missed |
| `mark-open` | `#8A958E` (outline) | `#7C8983` (outline) | Open deeds and today in progress, always dashed or outlined, never filled |
| `danger` | `#A3332C` | `#E5736A` | Destructive text (stop sharing, delete) |
| `overlay` | `#16201B` | `#000000` | Day note dialog shade |
| `qr-ink` | `#16201B` | `#16201B` | Share QR squares; the same in both themes so cameras always read dark on light |
| `qr-paper` | `#FFFFFF` | `#FFFFFF` | Share QR background and quiet zone |

Every mark has its own shape too (check, half filled circle, cross, dashed outline), so colour is never the only signal.

## Colour palettes

Golden horizon is the default. The other palettes change the canvas, surfaces, text and controls. Marks, alerts and QR colours use the shared values above. Each cell gives the light and dark values in order.

| Token | Fajr | Green | Cream | Sky | Gray |
| --- | --- | --- | --- | --- | --- |
| `bg` | `#EEF6FC` / `#11151A` | `#F4F6F3` / `#0E1411` | `#F8F3E9` / `#1B1713` | `#F1F7FC` / `#0F1922` | `#F4F4F4` / `#101010` |
| `surface` | `#FFFDF8` / `#191F26` | `#FFFFFF` / `#17201B` | `#FFFBF3` / `#251E18` | `#FFFFFF` / `#162531` | `#FFFFFF` / `#191919` |
| `surface-muted` | `#E4EFF8` / `#222A33` | `#EDF0EC` / `#222C27` | `#F2EADB` / `#30271F` | `#E8F2FA` / `#1D2E3C` | `#EDEDED` / `#222222` |
| `track` | `#DCEAF5` / `#29323D` | `#E6EAE6` / `#26312B` | `#EAE0CF` / `#372E25` | `#DCEAF5` / `#233747` | `#E5E5E5` / `#292929` |
| `border` | `#E4D7B7` / `#343C44` | `#E1E6E2` / `#26312B` | `#DDD1BB` / `#43372C` | `#D7E5F1` / `#2B4050` | `#DCDCDC` / `#303030` |
| `border-strong` | `#CBB684` / `#524A38` | `#C9D1CB` / `#2C3832` | `#C7B79A` / `#66533F` | `#AABFD1` / `#476078` | `#BFBFBF` / `#535353` |
| `text` | `#172533` / `#D3D8DE` | `#16201B` / `#E7EDE9` | `#34291F` / `#F5EBDD` | `#132D42` / `#E4F2FF` | `#191919` / `#F2F2F2` |
| `text-muted` | `#495A69` / `#99A3AD` | `#56625B` / `#A2AFA7` | `#665544` / `#C9B8A5` | `#405B70` / `#AFC6D9` | `#505050` / `#BDBDBD` |
| `primary` | `#75550E` / `#DFBE76` | `#0F5C45` / `#7FD3A8` | `#734B2B` / `#E7BE91` | `#175B86` / `#95CFF8` | `#303030` / `#E0E0E0` |
| `primary-soft` | `#F7EFE0` / `#2B261C` | `#EAF4EE` / `#15281D` | `#F3E7D6` / `#31261B` | `#E5F2FC` / `#172F42` | `#EFEFEF` / `#252525` |
| `on-primary` | `#FFFFFF` / `#16120A` | `#FFFFFF` / `#08140D` | `#FFFFFF` / `#27190D` | `#FFFFFF` / `#102637` | `#FFFFFF` / `#151515` |

## Flame colours

The streak flame (decision 0068) blends the palette's primary with these two, so it follows the theme in light and dark.

| Token | Value | Use |
| --- | --- | --- |
| `--flame-warm` | `#FFE9A8` | Warm tip, mixed 55% into the primary |
| `--flame-light` | `#FFF6D8` | Light core, mixed 80% into the primary |

In the light theme the flame mixes the primary with `--surface` instead: 45% surface for the tip and 90% for the core, so a dark primary does not turn muddy, and the glow is wider.

## Badge colours

Each badge (decision 0068) has its own colour, the same in both themes, because the medallion carries its own dark face. A badge not yet earned uses `mark-open` instead. The medallion mixes its colour with `badge-shine` for light edges and with `badge-shade` for the face. A record badge counts days that counted for the streak: a grace day keeps the streak but adds no day to it.

| Token | Value | Badge |
| --- | --- | --- |
| `badge-green` | `#3FB97C` | 3 counted days in a streak |
| `badge-amber` | `#F2A93B` | 7 counted days in a streak |
| `badge-sky` | `#4FB3E8` | 30 counted days in a streak |
| `badge-violet` | `#8C7CF0` | 100 counted days in a streak |
| `badge-gold` | `#E5C15A` | 365 counted days in a streak |
| `badge-plum` | `#B06AD9` | A full Ramadan |
| `badge-teal` | `#2EC4B6` | All five prayers in congregation, 7 days |
| `badge-coral` | `#FF8A5B` | Fajr in congregation, 40 days |
| `badge-shine` | `#FFFFFF` | Light edges and the icon |
| `badge-shade` | `#050A10` | The medallion face |

## Score bands

| Token | Value | Meaning |
| --- | --- | --- |
| `band-good` | 80% | At or above: `mark-done` colour |
| `band-mid` | 50% | At or above, below good: `mark-partial` colour; below: `mark-missed` colour |

## Type

Type sizes are in rem, so they follow the text size the person sets on the phone or in the browser (#73).

| Token | Value |
| --- | --- |
| `font-family` | IBM Plex Sans Arabic (covers Arabic and Latin); Noto Sans Arabic to compare, `___` |
| `line-height-body` | 1.5 |
| `size-micro` | 0.625 rem (10 px): a count inside a tiny day cell |
| `size-caption-small` | 0.6875 rem (11 px): small print under a number or a day, such as a weekday letter |
| `size-caption` | 0.8125 rem (13 px at the default text size) |
| `size-body` | 1 rem, 16 px at the default text size (never below for body text) |
| `size-label` | 0.9375 rem (15 px) |
| `size-title` | 1.0625 rem (17 px) |
| `size-screen` | 1.5 rem (phone), 1.625 rem (tablet) |
| `size-headline` | 2.25 rem (36 px): the period percent at the top of the reports page |
| `weight-regular`, `weight-medium`, `weight-semibold`, `weight-bold` | 400, 500, 600, 700 |

## Size and space

| Token | Value |
| --- | --- |
| `touch-min` | 48 px for every interactive control outside the daily sheet rows |
| `mark-touch` | at least 44 px (`max(44px, 2.75rem)`): tap area of mark buttons, slot chips, slot headings and deed rows on the daily sheet (#73) |
| `mark-face` | 2 rem (32 px): the drawn face of a mark button inside its tap area |
| `mark-icon` | 1.25 rem: icon inside a mark face and the fold chevron |
| `radius-mark` | 8 px: corner of a mark face |
| `strip-block` | `mark-touch` plus `gap-s`: height of the sticky slot chip strip; slot headings stick below it |
| `bar-thickness` | 0.375 rem: the progress bar on the today line |
| `name-min` | 7 rem: narrowest a deed name gets before the mark buttons move to the next line |
| `day-bars-height` | 5 rem: height of the bar per day on the reports page, so it grows with the text size |
| `bar-gap` | 2 px: space between two day bars, so 30 bars still fit at 320 px |
| `radius-bar` | 3 px: corners of a day bar |
| `sign-dot` | 4 px: the dot under a day bar that has a day note |
| `count-input` | 6 rem: width of the field for typing a count |
| `rail-width` | 96 px (navigation rail on tablet and wide web) |
| `gap-xs`, `gap-s`, `gap-m`, `gap-l` | 4, 8, 12, 16 px |
| `page-gutter` | 16 px (phone), 28 px (tablet) |
| `radius-control` | 14 px |
| `radius-card` | 16 to 18 px |
| `radius-pill` | half the height |
| `stroke-thin`, `stroke-strong` | 1 px, 2 px | Card edges and outlined day cells |

## Layout breakpoints (ADR 0022)

| Token | Value | Layout |
| --- | --- | --- |
| `bp-medium` | 600 dp | Below: phone, one column, bottom tabs |
| `bp-expanded` | 840 dp | From here: two panes and a navigation rail |
| `content-max` | `72rem` | Content width cap on a wide web window. Provisional. ___ Owner to confirm. |
| `dialog-max-width` | 36 rem | Maximum width of the day note dialog |
| `overlay-opacity` | 45% (light), 65% (dark) | Tint of the shade behind the day note dialog |
