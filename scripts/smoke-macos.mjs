import assert from "node:assert/strict";
import { spawn, execFileSync } from "node:child_process";
import { access, mkdtemp, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

assert.equal(process.platform, "darwin", "This smoke test requires macOS.");
const root = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const binary = join(
  root,
  "src-tauri/target/release/bundle/macos/LUMA LAB.app/Contents/MacOS/luma-lab",
);
await access(binary);
const home = await mkdtemp(join(tmpdir(), "luma-phase1-launch-"));
const app = spawn(binary, [], {
  env: { ...process.env, HOME: home },
  stdio: ["ignore", "pipe", "pipe"],
});
let output = "";
for (const stream of [app.stdout, app.stderr]) {
  stream.on("data", (chunk) => {
    output = (output + chunk.toString()).slice(-8192);
  });
}
const exited = new Promise((resolveExit, reject) => {
  app.once("error", reject);
  app.once("exit", (code, signal) => resolveExit({ code, signal }));
});
let startupTimer;
try {
  await Promise.race([
    exited.then(({ code, signal }) => {
      throw new Error(`App exited during startup (${code ?? signal}).\n${output}`);
    }),
    new Promise((ready) => {
      startupTimer = setTimeout(ready, 5000);
    }),
  ]);
  const database = join(
    home,
    "Library/Application Support/studio.lumalab.desktop/workspace.sqlite3",
  );
  await access(database);
  app.kill("SIGTERM");
  const forceStop = setTimeout(() => app.kill("SIGKILL"), 5000);
  try {
    await exited;
  } finally {
    clearTimeout(forceStop);
  }
  const state = execFileSync(
    "/usr/bin/sqlite3",
    [database, "SELECT max(version) FROM schema_migrations; SELECT count(*) FROM projects;"],
    { encoding: "utf8" },
  ).trim();
  assert.equal(state, "1\n0", "Expected schema 1 and no projects in the isolated HOME.");
  console.log("PASS: native app stayed running for 5 seconds and initialized an isolated schema 1 database.");
  console.log("Startup only: GUI interactions, Finder installation and Gatekeeper are NOT verified.");
} finally {
  clearTimeout(startupTimer);
  if (app.exitCode === null && app.signalCode === null && app.pid) {
    app.kill("SIGKILL");
    await exited;
  }
  await rm(home, { recursive: true, force: true });
}
