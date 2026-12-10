// A QR code made while the site builds, so no outside service sees the address.
import qrcode from "qrcode-generator";

const QUIET_ZONE = 4;

/**
 * The QR code for `text` as one SVG path (`d`) and the side of its square, in
 * modules. Level M survives a smudged screen. Type 0 picks the smallest size.
 */
export function qrPath(text) {
  const qr = qrcode(0, "M");
  qr.addData(text);
  qr.make();
  const count = qr.getModuleCount();
  let d = "";
  for (let row = 0; row < count; row += 1) {
    for (let col = 0; col < count; col += 1) {
      if (qr.isDark(row, col)) {
        d += `M${col + QUIET_ZONE} ${row + QUIET_ZONE}h1v1h-1z`;
      }
    }
  }
  return { d, size: count + QUIET_ZONE * 2 };
}
