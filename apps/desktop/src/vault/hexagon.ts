/** The length of the hexagon's outline, in the units of its dashes. */
export const LINE = 90;
const GAP = 1.5;
/** So that a single weak password among thousands can still be seen. */
const LEAST = 4;

/** Divides the outline between the amounts. */
export function arcs(amounts: number[]): { from: number; length: number }[] {
  const total = amounts.reduce((sum, amount) => sum + amount, 0);
  const sizes = amounts.map((amount) => (amount ? Math.max(LEAST, (amount / total) * LINE) : 0));
  const scale = LINE / (sizes.reduce((sum, size) => sum + size, 0) || 1);
  const gap = sizes.filter(Boolean).length > 1 ? GAP : 0;
  let from = 0;
  return sizes.map((size) => {
    const arc = { from, length: size ? size * scale - gap : 0 };
    from += size * scale;
    return arc;
  });
}

/** A hexagon that starts at the top. */
export const OUTLINE = `M${
  Array.from({ length: 6 }, (_, i) => {
    const angle = (Math.PI / 3) * i - Math.PI / 2;
    return `${(70 + 58 * Math.cos(angle)).toFixed(2)} ${(70 + 58 * Math.sin(angle)).toFixed(2)}`;
  }).join("L")
}Z`;
