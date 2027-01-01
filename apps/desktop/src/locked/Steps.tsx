const STEPS = ["Password", "Vault", "Backups", "Recovery", "Ready"] as const;

/** How far setup is. */
export function Steps({ at }: { at: typeof STEPS[number] }) {
  const index = STEPS.indexOf(at);
  return (
    <ol className="steps" aria-label="Setup">
      {STEPS.map((step, i) => (
        <li key={step} className={i <= index ? "on" : undefined} aria-current={i === index ? "step" : undefined}>{step}</li>
      ))}
    </ol>
  );
}
