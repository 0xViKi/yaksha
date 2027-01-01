import { Button, PasswordField } from "../ui";

export type SecretValue = { text: string; recoveryKey: boolean };

/** The password or the recovery key of a backup. */
export function SecretEntry({ value, onChange }: { value: SecretValue; onChange: (value: SecretValue) => void }) {
  return (
    <>
      <PasswordField label={value.recoveryKey ? "Recovery key" : "Master password"} value={value.text}
        hint="The one the vault had when the backup was made. If you have replaced your recovery key since, use the new one."
        onChange={(event) => onChange({ ...value, text: event.target.value })} />
      <Button kind="link" onClick={() => onChange({ text: "", recoveryKey: !value.recoveryKey })}>
        {value.recoveryKey ? "Use the master password instead" : "Use the recovery key instead"}
      </Button>
    </>
  );
}
