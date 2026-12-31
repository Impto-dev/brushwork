// Makes the installer. It has the editor, the program for AI helpers and all licences in it.
import { spawnSync } from "node:child_process";
import { copyFileSync, cpSync, existsSync, mkdirSync, readdirSync, readFileSync, rmSync } from "node:fs";
import { homedir } from "node:os";
import { delimiter, join, resolve } from "node:path";
import { licences } from "./licences.mjs";

const TARGET = "x86_64-pc-windows-msvc";
const root = process.cwd();
const env = process.env;
const pathKey = Object.keys(env).find((k) => k.toUpperCase() === "PATH") ?? "PATH";
env[pathKey] = [join(homedir(), ".cargo", "bin"), env[pathKey]].join(delimiter);
env.CARGO_BUILD_JOBS ??= "4";
const target = resolve(env.CARGO_TARGET_DIR ?? "target");
// The packager works in another folder, so it needs the whole path too.
env.CARGO_TARGET_DIR = target;
// A fresh Windows misses the Visual C++ files, so they go inside. And nobody needs to know the
// folders of the computer this was built on.
env.CARGO_ENCODED_RUSTFLAGS = ["-Ctarget-feature=+crt-static", `--remap-path-prefix=${homedir()}=~`, `--remap-path-prefix=${root}=.`].join("\x1f");
// The same for Luau, which is C++.
env.CXXFLAGS_x86_64_pc_windows_msvc = `/d1trimfile:${homedir()}\\`;

function run(command, args, cwd = root) {
  const done = spawnSync(command, args, { cwd, env, stdio: "inherit" });
  if (done.status !== 0) process.exit(done.status || 1);
}

const version = /version = "(.+?)"/.exec(readFileSync("Cargo.toml", "utf8"))[1];
const wanted = JSON.parse(readFileSync("app/package.json", "utf8")).version;
if (version !== wanted) throw new Error(`Cargo.toml says ${version} and app/package.json says ${wanted}`);

run("cargo", ["build", "--release", "--locked", "--target", TARGET, "-p", "brushwork-mcp"]);

const extra = join(target, "installer");
rmSync(extra, { recursive: true, force: true });
mkdirSync(join(extra, "skill"), { recursive: true });
copyFileSync("LICENSE", join(extra, "LICENSE.txt"));
copyFileSync(join(target, TARGET, "release", "brushwork-mcp.exe"), join(extra, "brushwork-mcp.exe"));
cpSync("skill/brushwork", join(extra, "skill/brushwork"), { recursive: true });
const found = licences(join(extra, "Licences of others.txt"));
console.log(`${found.packages} packages, ${found.texts} licence texts. Without a text of their own: ${found.bare.join(", ") || "none"}`);

// Straight with Node, because the packager looks for pnpm and that may not be installed.
run(process.execPath, ["node_modules/typescript/bin/tsc"], join(root, "app"));
run(process.execPath, ["node_modules/vite/bin/vite.js", "build", "--logLevel", "error"], join(root, "app"));
const config = { build: { beforeBuildCommand: "" }, bundle: { active: true, targets: ["nsis"], resources: { [`${extra.replaceAll("\\", "/")}/`]: "./" } } };
run(process.execPath, [join(root, "app/node_modules/@tauri-apps/cli/tauri.js"), "build", "--target", TARGET, "--config", JSON.stringify(config)], join(root, "app"));

const folder = join(target, TARGET, "release/bundle/nsis");
const file = readdirSync(folder).find((f) => f.includes(`_${version}_`) && f.endsWith(".exe"));
if (!file || !existsSync(join(folder, file))) throw new Error("The installer was not made");
// These would give away who built it, or stop it from starting on a fresh Windows.
for (const exe of [join(target, TARGET, "release/brushwork.exe"), join(extra, "brushwork-mcp.exe")]) {
  const data = readFileSync(exe).toString("latin1");
  if (data.toLowerCase().includes(homedir().toLowerCase())) throw new Error(`${exe} has the folder of this computer in it. If it was built before without this script: cargo clean -p mlua-sys --release --target ${TARGET}`);
  const missing = /\b(vcruntime|msvcp)\d+\w*\.dll/i.exec(data);
  if (missing) throw new Error(`${exe} needs ${missing[0]}`);
}
console.log(join(folder, file));
