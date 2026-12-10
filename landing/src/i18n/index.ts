// Every visible word on the site comes from ar.json or en.json. Templates read
// keys from here and hold no text of their own. `cargo xtask site check` fails
// when the two files do not have the same keys.
import ar from "./ar.json";
import en from "./en.json";

export type Lang = "ar" | "en";
export type Page = "home" | "get";
export type Text = typeof ar;

const text: Record<Lang, Text> = { ar, en };

export const dir: Record<Lang, "rtl" | "ltr"> = { ar: "rtl", en: "ltr" };

/** The Open Graph locale of each language. */
export const locale: Record<Lang, string> = { ar: "ar_AR", en: "en_US" };

/** The link preview card of each language, under `public/og/`. */
export const cardPath: Record<Lang, string> = {
  ar: "/og/werdy-card-ar.png",
  en: "/og/werdy-card-en.png",
};

export const other: Record<Lang, Lang> = { ar: "en", en: "ar" };

export function textFor(lang: Lang): Text {
  return text[lang];
}

/** The path of a page in a language. Arabic has no prefix: `/`, `/get/`. */
export function pathFor(lang: Lang, page: Page): string {
  const prefix = lang === "ar" ? "/" : "/en/";
  return page === "home" ? prefix : `${prefix}get/`;
}
