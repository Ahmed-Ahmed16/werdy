// Small formatters for the Get werdy page. They run at build time.

/**
 * A file size in megabytes with one decimal, for example "41.2". Decimal
 * megabytes (1,000,000 bytes), like Android's file manager. Returns null for
 * anything that is not a positive whole number of bytes.
 */
export function formatSizeMb(bytes) {
  if (!Number.isSafeInteger(bytes) || bytes <= 0) return null;
  return (bytes / 1_000_000).toFixed(1);
}

/**
 * A release date in the reader's language, for example "10 December 2026".
 * Western digits in both languages, and the UTC day, so the page does not
 * depend on the machine that builds it. Returns null when the date is not
 * valid.
 */
export function formatDate(iso, lang) {
  const time = Date.parse(iso ?? "");
  if (Number.isNaN(time)) return null;
  const locale = lang === "ar" ? "ar-u-nu-latn" : "en-GB";
  return new Intl.DateTimeFormat(locale, { dateStyle: "long", timeZone: "UTC" }).format(time);
}
