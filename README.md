# GMod Map Editor

A free, open source map editor for Garry's Mod. The name is a placeholder.

**Very early.** The window opens and the views move, but you can't open or edit maps yet.

## Run it
You need Windows, [Rust](https://rustup.rs), Node.js 24 and Visual Studio Build Tools (C++).

```
npx pnpm@10.34.8 install
npx pnpm@10.34.8 dev
```

`node scripts/check.mjs` runs every check. To run it before each commit: `git config core.hooksPath .githooks`

## Where things are
- `crates/vmf`: reads and writes map files without changing anything you didn't edit
- `app/src`: the interface
- `app/src-tauri`: the desktop window
- `local-maps/`: put your own `.vmf` files here to test them. Git ignores it.

## Licence
[GPL-3.0-or-later](LICENSE). Garry's Mod and Source belong to Facepunch Studios and Valve. This project is not connected to them.
