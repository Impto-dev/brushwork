# Brushwork

A free, open source map editor for Garry's Mod.

**Very early.** It opens, builds and changes maps with your game's textures and props, compiles them and opens them in Garry's Mod. Beginner mode guides you through a first map. Advanced mode has every tool, with Blender keys, Hammer keys or your own.

## Run it
You need Windows, [Rust](https://rustup.rs), Node.js 24 and Visual Studio Build Tools (C++).

```
npx pnpm@10.34.8 install
npx pnpm@10.34.8 dev
```

`node scripts/check.mjs` runs every check. To run it before each commit: `git config core.hooksPath .githooks`

## Where things are
- `crates/vmf`: reads and writes map files without changing anything you didn't edit
- `crates/scene`: turns brushes and terrain into shapes to draw
- `crates/edit`: every change you can make to a map, and the check that brushes stay valid
- `crates/script`: runs Lua tools that use those changes. They can reach only the open map. The ready-made ones are in `crates/script/tools`
- `crates/build`: checks a map, runs the game's compilers, explains what they say and starts the game
- `crates/content`: finds Garry's Mod and reads its textures, models and Workshop addons
- `app/src`: the interface
- `app/src-tauri`: the desktop window
- `local-maps/`: put your own `.vmf` files here to test them. Git ignores it.

## Licence
[GPL-3.0-or-later](LICENSE). Garry's Mod and Source belong to Facepunch Studios and Valve. This project is not connected to them.
