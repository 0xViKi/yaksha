import { PasswordField, StrengthMeter, useStrength } from "../ui";

export type NewPasswordValue = { password: string; again: string };

/** What is wrong with the two entries, or null. Rust checks the password itself. */
export function problemWith({ password, again }: NewPasswordValue): string | null {
  if ([...password].length < 12) return "Use at least 12 characters.";
  if (password !== again) return "The two passwords are different.";
  return null;
}

export function NewPassword(
  { value, onChange, label = "New master password" }: {
    value: NewPasswordValue;
    onChange: (value: NewPasswordValue) => void;
    label?: string;
  },
) {
  const strength = useStrength(value.password);
  const problem = problemWith(value);
  return (
    <>
      <PasswordField label={label} value={value.password}
        hint={strength ? <StrengthMeter strength={strength} /> : "At least 12 characters. Four or more unrelated words work well."}
        onChange={(event) => onChange({ ...value, password: event.target.value })} />
      <PasswordField label="Type it again" value={value.again} hint={value.again && problem}
        onChange={(event) => onChange({ ...value, again: event.target.value })} />
    </>
  );
}
