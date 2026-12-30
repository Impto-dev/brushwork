// Runs every check. The Git hook runs this before each commit, and so does CI.
import { spawn } from "node:child_process";
import { homedir } from "node:os";
import { delimiter, join } from "node:path";

const env = { ...process.env };
const pathKey = Object.keys(env).find((k) => k.toUpperCase() === "PATH") ?? "PATH";
env[pathKey] = [join(homedir(), ".cargo", "bin"), env[pathKey]].join(delimiter);
// Leave some of the computer free.
env.CARGO_BUILD_JOBS ??= "4";

function run([name, command, cwd = "."]) {
  return new Promise((resolve) => {
    const child = spawn(command, { cwd, env, shell: true });
    let output = "";
    child.stdout.on("data", (d) => (output += d));
    child.stderr.on("data", (d) => (output += d));
    child.on("close", (code) => {
      console.log(`${code === 0 ? "ok    " : "FAILED"} ${name}`);
      if (code !== 0) {
        console.log(output);
        process.exitCode = 1;
      }
      resolve(code === 0);
    });
  });
}

async function inOrder(steps) {
  for (const step of steps) if (!(await run(step))) return false;
  return true;
}

// The desktop window needs the built interface, so that comes first.
if (await run(["Interface types and build", "npx tsc && npx vite build --logLevel error", "app"])) {
  await Promise.all([
    run(["Interface tests", "npx vitest run --reporter=dot", "app"]),
    inOrder([
      ["Rust formatting", "cargo fmt --all --check"],
      ["Rust warnings", "cargo clippy --quiet --locked --workspace --all-targets -- -D warnings"],
      ["Rust tests", "cargo test --quiet --locked --workspace"],
    ]),
  ]);
}
