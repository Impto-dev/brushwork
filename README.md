# Brushwork Editor

**A free, open source map editor for Garry's Mod.** Build with your game's own textures and props, see the lighting while you work, and press Play to walk around in it.

[**Download for Windows**](https://github.com/Impto-dev/brushwork/releases) · [Install it](#install-it) · [Report a problem](https://github.com/Impto-dev/brushwork/issues)

<img src="docs/pictures/station.webp" width="100%" alt="A subway station in Advanced mode, with a bin selected, its settings on the right and textures below" />

> **Very early.** Version 0.3.0 is a test version, so keep copies of maps you care about.

## What it does

- **Two modes.** Beginner guides you through a first map. Advanced has every tool, with Blender keys, Hammer keys or your own
- **Light while you build.** No compiling needed to see your lamps and sun. It is close to the game's light, not the same
- **Doors, buttons and lamps.** [Link them](#make-things-work) and try them without starting the game
- **Walk and hide.** [Go through your map on foot](#walk-around), and [hide what is in the way](#hide-and-group-things)
- **Reflections.** [One button](#make-reflections) makes shiny floors, glass and water show your map
- **Land.** [Make hills, valleys and islands](#make-land), then shape and paint them
- **Your own models.** [Drop in a Blender file](#use-your-own-blender-models) and use it as a prop
- **Workshop maps.** [Open one from its link](#open-a-map-from-the-workshop), and [share your own](#share-a-map)
- **AI, if you want it.** [Claude Code or Codex can build with you](#let-an-ai-use-it)

<table>
<tr><td width="50%"><img src="docs/pictures/links.webp" width="100%" alt="A button linked to a door and a lamp, with lines that say what each one does" /><br /><sub>A button that opens a door</sub></td><td width="50%"><img src="docs/pictures/try-it.webp" width="100%" alt="Trying it: the button was pressed, the door is open, and a list says what happened" /><br /><sub>Trying it, without the game</sub></td></tr>
<tr><td><img src="docs/pictures/terrain.webp" width="100%" alt="Hills in the terrain tool, with the brush on the ground" /><br /><sub>Shaping land</sub></td><td><img src="docs/pictures/house.webp" width="100%" alt="Walking through the living room of an old house in Beginner mode" /><br /><sub>Walking through a house</sub></td></tr>
</table>

## Install it
Get `Brushwork-Editor-setup.exe` from [Releases](https://github.com/Impto-dev/brushwork/releases). It needs Windows 10 or 11 and Garry's Mod, and no administrator rights. It is not signed yet, so Windows warns about it: press **More info**, then **Run anyway**. `SHA256.txt` beside it lets you check the file. Your maps are in `Documents\Brushwork`; removing the program leaves them there.

`node scripts/installer.mjs` makes it from the code. The editor, the program for AI helpers and the licences of everything inside go in.

## Run it from the code
You need Windows, [Rust](https://rustup.rs), Node.js 24 and Visual Studio Build Tools (C++).

```
npx pnpm@10.34.8 install
npx pnpm@10.34.8 dev
```

`node scripts/check.mjs` runs every check. To run it before each commit: `git config core.hooksPath .githooks`

## Make things work

Buttons that open doors, lamps that come on, alarms: pick something, press **Make it work** and choose what it sets off. Say it in a sentence, draw a line from one thing to the other, or join them on a board. Then try it right there: press the button in the map and see what happens, step by step, without starting the game. Moving things, lamps, sounds and waiting are shown; the rest only in Garry's Mod.

The cog opens **Preferences**, where you choose which of these you see, for Beginner and Advanced each.

## Walk around

Press **Walk** (or `` Shift+` ``) to go through your map on foot. You are as tall and as fast as in the game: walls and props stop you, stairs and ladders work, `Space` jumps, `Ctrl` ducks and `Shift` runs.

- Your mouse stays free, so every tool keeps working. Hold the right mouse button to look around, and `WASD` walks
- In Preferences you can choose **Like in the game**: then the mouse always looks around and you build at the cross. `Esc` stops
- While you **Try it**, `E` opens doors and presses buttons, and zones notice you

## Hide and group things

**H** hides what is selected, **Shift+H** hides everything else and **Alt+H** shows it all again. In Advanced, **Visgroups** beside the outliner has groups to show and hide together, the same ones Hammer uses. Drag things into a group, or one group into another. Hiding only clears your view: what you hid is still in the game, unless you choose to leave it out.

## Make reflections

Shiny floors, glass and water show pictures of your map, and only Garry's Mod can take those. Press **Play** and then **Make reflections**: Brushwork puts a point in each room that has none, and the game loads the map a few times to take them. In Advanced, the round button beside Play shows every point, and lets you choose the size and whether they are for HDR on, off or both.

Brushwork sets the game back as it was, and closes it only when it started it. The pictures are kept and go into every later build, also when you share the map. Make them again after big changes.

## Make land

**Terrain** makes hills, peaks, a valley, an island or a crater in one go, or takes the shape of a picture: light is high, dark is low. On an empty map it adds sky, sun and a player start, so you can play it right away. After that you shape it with a brush, paint it with two textures, and lay footpaths, roads and riverbeds over it. In Advanced, **Make terrain** turns any flat side with four corners into land.

## Use props from your other games
Garry's Mod can use the content of other games you own, such as Left 4 Dead 2, Portal 2 or Day of Defeat: Source. Install the game, tick it in Garry's Mod (the controller icon at the bottom right of the main menu), close Garry's Mod and press **Look again** in Brushwork. Its textures and props are then in the lists, and maps with them compile. Pick a game above the list (Beginner) or a game and folder beside it (Advanced) to see only its things.

Players need that game too, or they see purple squares and red ERROR signs. The bar at the bottom says which games your map needs, and **Show** finds the things that need them. Brushwork never packs these files, because the Workshop rules forbid it.

Some props and textures are broken in the games themselves, because a texture is missing. The lists leave them out until you tick **Show broken ones**.

## Use your own Blender models
Drop a `.blend`, `.glb`, `.fbx` or `.obj` file in the window. Beginner makes it one prop, or blocks you can change. In Advanced you choose for each part: a prop, blocks, a ladder players can climb, or only something to bump into. Garry's Mod's own model compiler makes the prop.

Save the file again and the map shows the new version a few seconds later. One click brings the old one back. Blocks and ladders don't follow: place the model again for new ones.

Players download nothing extra, because each map carries the models it uses. Yours are kept in `Documents\Brushwork\models`.

- `.blend` and `.fbx` need [Blender](https://www.blender.org) on your computer. The other kinds don't.
- Textures come along when they are pictures. Patterns that Blender works out itself become one colour: bake them to a picture first.
- Shine and bump textures are left out for now, and these props always stand still.

## Open a map from the Workshop
Press **Open** and paste the link of its Workshop page. Brushwork downloads the map, turns it back into blocks and opens it as a copy in `Documents\Brushwork`. A `.bsp` or `.gma` file works too: choose it or drop it in the window. Maps you are subscribed to are not downloaded again.

Finished maps often carry their own textures and models. Brushwork keeps those in its own folder (`%LOCALAPPDATA%\io.github.impto-dev.brushwork-editor\map files`) and puts nothing in your game. When you compile, the ones your map uses go inside it.

If something in a map shows purple, click **missing** in the bar at the bottom. Brushwork looks for a finished map on your computer that has it, or takes a link.

- The first time, it asks to download two free programs: Valve's [SteamCMD](https://developer.valvesoftware.com/wiki/SteamCMD) and [BSPSource](https://github.com/ata4/bspsrc) (public domain, with its own Java). It uses them only when their SHA-256 is the one written in `crates/workshop/src/tools.rs`. SteamCMD then updates itself from Valve.
- A map that was turned back is never quite the original. Many compile right away, others need repairs. A very big map can be over the compiler's limits, even when the original just fitted. Brushwork then has the game's own tool count it, and **Make it fit** turns just enough small shapes into props.
- Sides nobody could see come back without their texture. Paint them when you take a wall away.
- Its soundscapes and particles come along, also when you give the map another name. So do textures, models and sounds that lie next to the map in its addon.
- Somebody else made it. Ask them before you share a changed one.

## Share a script
Scripts are small tools that build or change things, such as a spiral staircase.

- **Give one away:** pick your script on the **Scripts** tab and press **Share**. Save it as a file, or copy it as text for a chat.
- **Get one:** drop the `.lua` file in the window, paste its text, or press **Bring in a script**. You see what it is before you add it.
- A script from somebody else gets the label "Not yours". It can change only the open map, can't reach your files or the internet, and is stopped when it puts something in the map that runs code in Garry's Mod, such as `lua_run`. Make your own copy to change it. That copy has no such stop, so read the code first.

## Share a map
**Share** builds the map with the best light, lists what goes along, takes the picture and uploads it with Garry's Mod's own tools. A new upload is hidden until you make it public on Steam. Things from someone else's Workshop addon stay out unless you choose to pack them. An AI can't upload.

## When something goes wrong
**Help** has **Report a problem**: say what happened, see exactly what goes along (version, Windows, graphics card, the size of the map, the last few steps), and it opens a page on GitHub with that filled in. Nothing is sent until you press Submit there. Folders and names of files are left out.

If the editor itself breaks or is closed by accident, your unsaved work is still there when you start it again.

When it starts, the editor asks GitHub whether there is a newer version, and says so in **Help**. Nothing about you is sent along, and **Preferences** turns it off.

## Let an AI use it
An AI program such as Claude Code or Codex starts `brushwork-mcp` and can then build, look at, check and compile maps, without a window or in the editor you have open. The station and the house in the pictures here were built that way. It runs on your computer, needs no key and doesn't use the internet itself. The pictures and lists it makes do go to the AI you use.

- It saves only in one folder (`Documents\Brushwork`, or the one after `--maps`) and keeps the old version of every map it saves over. It can read `.vmf` files anywhere.
- To watch it work, press **AI** in the editor and tick **Let an AI work on this map**. You see every step, can stop it, and can take back one step or all of them. It is off each time the editor starts.
- For that the editor listens on this computer only (127.0.0.1), and only while it is on. A secret in your own settings folder keeps other programs and web pages out.
- In the open editor the AI can't drop work you have not saved, can't undo your changes, and doesn't save over a map from another folder. It saves in `Documents\Brushwork` there.
- It can't start the game or put maps in it. Open the map in Brushwork and press Play.

```
claude mcp add --scope user brushwork -- "%LOCALAPPDATA%\Brushwork Editor\brushwork-mcp.exe"
codex mcp add brushwork -- "%LOCALAPPDATA%\Brushwork Editor\brushwork-mcp.exe"
```

From the code it is `cargo build --release -p brushwork-mcp`, and then the full path of `target\release\brushwork-mcp.exe`.

Codex stops waiting after a while, so add `tool_timeout_sec = 1800` under `[mcp_servers.brushwork]` in its `config.toml` for long compiles. The mapping skill is in `skill/brushwork`. Copy that folder to `~/.claude/skills` for Claude Code. Other programs get the same text from the `guide` tool.

## Where things are
- `crates/vmf`: reads and writes map files without changing anything you didn't edit
- `crates/scene`: turns brushes and terrain into shapes to draw
- `crates/edit`: every change you can make to a map, and the check that brushes stay valid
- `crates/script`: runs Lua tools that use those changes. They can reach only the open map. The ready-made ones are in `crates/script/tools`
- `crates/session`: the open map with undo and safe saving, and where scripts are kept
- `crates/picture`: draws a map without a window or graphics card
- `crates/desk`: the tools an AI gets, and the way into the open editor
- `crates/mcp`: the program that offers those tools over the Model Context Protocol
- `skill/brushwork`: teaches an AI how to map well
- `crates/build`: checks a map, runs the game's compilers, explains what they say and starts the game
- `crates/share`: finds what a map uses, packs it and puts it on the Steam Workshop
- `crates/models`: makes game models and blocks out of Blender files
- `crates/workshop`: gets finished maps from the Workshop and turns them back into blocks
- `crates/content`: finds Garry's Mod and reads its textures, models and Workshop addons
- `app/src`: the interface
- `app/src-tauri`: the desktop window
- `local-maps/`: put your own `.vmf` files here to test them. Git ignores it.

## Licence
[GPL-3.0-or-later](LICENSE). Garry's Mod and Source belong to Facepunch Studios and Valve. This project is not connected to them.
