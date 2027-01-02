// Builds the program that browsers start, and puts it where Tauri looks for programs to pack beside the app.
import { execFileSync } from "node:child_process";
import { copyFileSync, mkdirSync } from "node:fs";
import { join } from "node:path";

const root = join(import.meta.dirname, "../..");
const host = /^host: (.+)$/m.exec(execFileSync("rustc", ["-vV"], { cwd: root, encoding: "utf8" }))[1];
// Set by Tauri when it builds for another kind of computer.
const target = process.env.TAURI_ENV_TARGET_TRIPLE || host;
const other = target === host ? [] : ["--target", target];
execFileSync("cargo", ["build", "--locked", "--release", "-p", "yaksha-bridge", ...other], { cwd: root, stdio: "inherit" });

const folder = join(import.meta.dirname, "src-tauri/binaries");
const end = target.includes("windows") ? ".exe" : "";
mkdirSync(folder, { recursive: true });
copyFileSync(join(root, "target", ...other.slice(1), `release/yaksha-bridge${end}`), join(folder, `yaksha-bridge-${target}${end}`));
