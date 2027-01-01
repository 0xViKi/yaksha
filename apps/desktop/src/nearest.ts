/** The possible amount that is nearest to what was typed. */
export function nearest(typed: number, min: number, max: number, step: number): number {
  const steps = Math.round((Math.min(max, Math.max(min, typed)) - min) / step);
  return min + steps * step;
}

export function choices(min: number, max: number, step: number): string {
  if (step === 1) return `From ${min} to ${max}.`;
  const all = Array.from({ length: (max - min) / step + 1 }, (_, i) => min + i * step);
  return `${all.slice(0, -1).join(", ")} or ${all.at(-1)}.`;
}
