// Builds the native messaging host and stages it where the Tauri bundler
// picks it up as a resource (src-tauri/binaries/velox-native-host.exe).
import { execSync } from "node:child_process";
import { chmodSync, copyFileSync, mkdirSync } from "node:fs";
import { join } from "node:path";

const root = process.cwd();
execSync("cargo build -p velox-native-host --release", { cwd: root, stdio: "inherit" });

const exeName = process.platform === "win32" ? "velox-native-host.exe" : "velox-native-host";
const source = join(root, "target", "release", exeName);
const destDir = join(root, "src-tauri", "binaries");
const dest = join(destDir, "velox-native-host.exe");

mkdirSync(destDir, { recursive: true });
copyFileSync(source, dest);
if (process.platform !== "win32") {
  chmodSync(dest, 0o755);
}
console.log(`native host staged: ${dest}`);
