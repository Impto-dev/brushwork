// Writes the licences of everything that ends up in the program. They have to go along with it.
import { execFileSync } from "node:child_process";
import { existsSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";

const TARGET = "x86_64-pc-windows-msvc";
const WEB = ["react", "react-dom", "scheduler", "three", "@tauri-apps/api"];
const LICENCE = /^(licen[cs]e|copying|copyright|notice|unlicense)/i;

const cargo = (...args) => execFileSync("cargo", args, { encoding: "utf8", maxBuffer: 1 << 28 });

/** Every licence file of a package, also of code from others inside it. */
function texts(folder, deep = 2) {
  const out = [];
  for (const e of readdirSync(folder, { withFileTypes: true })) {
    if (e.isFile() && LICENCE.test(e.name) && !/\.(rs|c|h|js|ts)$/.test(e.name)) out.push(readFileSync(join(folder, e.name), "utf8").replace(/\r/g, "").trim());
    else if (e.isDirectory() && deep && !["node_modules", "tests", "examples", ".github"].includes(e.name)) out.push(...texts(join(folder, e.name), deep - 1));
  }
  return [...new Set(out)].filter(Boolean);
}

function rust() {
  const all = JSON.parse(cargo("metadata", "--format-version", "1", "--locked", "--filter-platform", TARGET));
  const nodes = new Map(all.resolve.nodes.map((n) => [n.id, n]));
  const todo = all.packages.filter((p) => ["brushwork", "brushwork-mcp"].includes(p.name)).map((p) => p.id);
  const seen = new Set(todo);
  while (todo.length) {
    for (const d of nodes.get(todo.pop()).deps) {
      // What only tests need is not in the program. Luau is a build dependency, and that is in it.
      if (seen.has(d.pkg) || d.dep_kinds.every((k) => k.kind === "dev")) continue;
      seen.add(d.pkg);
      todo.push(d.pkg);
    }
  }
  return all.packages.filter((p) => p.source && seen.has(p.id)).map((p) => ({ name: `${p.name} ${p.version}`, licence: p.license ?? "", home: p.repository ?? "", texts: texts(dirname(p.manifest_path)) }));
}

function web() {
  return WEB.map((name) => {
    const near = [join("app/node_modules", name), join("app/node_modules/.pnpm/node_modules", name), join("node_modules/.pnpm/node_modules", name)].find(existsSync);
    if (!near) throw new Error(`${name} is not installed`);
    const p = JSON.parse(readFileSync(join(near, "package.json"), "utf8"));
    return { name: `${name} ${p.version}`, licence: p.license ?? "", home: p.repository?.url ?? p.repository ?? "", texts: texts(near, 0) };
  });
}

export function licences(file) {
  const list = [...rust(), ...web()].sort((a, b) => a.name.localeCompare(b.name));
  const unknown = list.filter((p) => !p.licence);
  if (unknown.length) throw new Error(`No licence known for ${unknown.map((p) => p.name).join(", ")}`);
  // Many packages have the same text, so each text is there once.
  const by = new Map();
  for (const p of list) for (const t of p.texts) by.set(t, [...(by.get(t) ?? []), p.name]);
  const bare = list.filter((p) => !p.texts.length);
  const line = "=".repeat(80);
  const parts = [
    "Brushwork Editor is made with the open source packages below. Thank you to everybody who works on them.\nBrushwork Editor itself has the GNU General Public License, version 3 or later. See LICENSE.txt.",
    list.map((p) => `${p.name}: ${p.licence}`).join("\n"),
    ...[...by].map(([text, names]) => `${names.join(", ")}\n\n${text}`),
  ];
  if (bare.length) parts.push(`These packages name their licence but have no text of their own. The texts above with the same name count for them.\n\n${bare.map((p) => `${p.name}: ${p.licence} ${p.home}`).join("\n")}`);
  writeFileSync(file, parts.join(`\n\n${line}\n\n`) + "\n");
  return { packages: list.length, texts: by.size, bare: bare.map((p) => `${p.name} (${p.licence})`) };
}
