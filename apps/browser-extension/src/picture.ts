// The part of the window with a QR code, as the app wants it: the brightness of each point.
import type { Part } from "./wire";

/** Points across. The app takes up to 600, and each message is limited. */
const MOST = 520;
/** QR codes need an empty edge. */
const EDGE = 20;

/** `across` is the width of the window in the units of the page, because screens have more points than that. */
export async function pointsOf(picture: string, part: Part, across: number): Promise<{ width: number; points: string }> {
  const bytes = Uint8Array.from(atob(picture.slice(picture.indexOf(",") + 1)), (letter) => letter.charCodeAt(0));
  const whole = await createImageBitmap(new Blob([bytes], { type: "image/png" }));
  const scale = whole.width / across;
  const size = Math.min(MOST, Math.round(Math.max(part.width, part.height) * scale));
  const width = size + 2 * EDGE;
  const draw = new OffscreenCanvas(width, width).getContext("2d")!;
  draw.fillStyle = "#fff";
  draw.fillRect(0, 0, width, width);
  const most = Math.max(part.width, part.height);
  draw.drawImage(whole, part.left * scale, part.top * scale, part.width * scale, part.height * scale,
    EDGE, EDGE, size * part.width / most, size * part.height / most);
  whole.close();
  const { data } = draw.getImageData(0, 0, width, width);
  let text = "";
  for (let at = 0; at < data.length; at += 4) {
    text += String.fromCharCode(Math.round(data[at]! * 0.3 + data[at + 1]! * 0.59 + data[at + 2]! * 0.11));
  }
  return { width, points: btoa(text) };
}
