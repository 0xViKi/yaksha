import type { ReactNode } from "react";

import { Logo } from "../Logo";

/** The guardian above a panel. Used whenever the vault is not open. */
export function Scene({ title, icon, children }: { title: string; icon?: ReactNode; children: ReactNode }) {
  return (
    <div className="scene">
      <header><Logo /></header>
      <main className="glass panel">
        <h1>{icon}{title}</h1>
        {children}
      </main>
    </div>
  );
}
