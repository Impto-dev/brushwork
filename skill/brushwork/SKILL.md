---
name: brushwork
description: Builds, changes, checks and compiles Garry's Mod (Source) maps with the Brushwork tools. Use when the user wants a GMod map, room, building or arena made or changed, a .vmf file looked at or fixed, or a leak or compile problem solved.
---

# Making maps with Brushwork

The tools come from the Brushwork MCP server: `guide`, `new_map`, `open_map`, `save_map`, `describe_map`, `run_script`, `undo`, `take_picture`, `find_assets`, `check_map`, `compile_map`. If they are missing, tell the user to connect Brushwork first.

## How to work

1. **Plan.** Decide rooms, sizes and how they connect, with coordinates, before building. Tell the user in a few lines. Pick a simple idea and do it well.
2. **Find.** Look up textures and props with `find_assets`, with `pictures: true`. Never guess a name. A guessed name shows as purple squares. When a result says `players need` a game, only use it if the user wants that: everybody without that game sees errors. Never use a result marked `BROKEN`: its texture is missing in the game.
3. **Shell first.** Build floors, walls, ceilings and doorways with one script. Take a picture from the top and from the corner with `cut`, so you see inside.
4. **Player start and light.** Then look again with `light: true`, from eye height.
5. **Details.** Trim, stairs, pillars, props. A few things per script, then a picture.
6. **Check and compile.** `check_map`, then `compile_map`. Fix every problem and compile again until there are none.
7. **Save** with `save_map` after every step that works.

After every change, look at a picture and name what is wrong with it. Your first version always has faults, so "it looks right" means you didn't look hard enough. Fix what you find and take the picture again.

Before you say it is done, take one lit picture from eye height in **every** room, on every stair from the top and from the bottom, and outside, and go through this list:

- Can a player walk everywhere: 64 wide paths, doors free, the first and last step of the stairs open from the front with 64 of floor before them?
- Does anything float, stick through a wall, or block a door or a window?
- Do doors and signs show their whole picture once? If not, use `map.fit`. Textures of whole walls with windows in them have named parts: `map.fit(block, "-y", "Window")` puts just the window on a side.
- Is a room too dark to find your way, or all the same brightness?
- Is there a large empty wall or floor, or one texture everywhere?
- Do windows, boards and trim line up on both sides of the wall?

If you know about a fault, fix it. Don't hand it over with an excuse.

If a step went wrong, `undo` it and run a better script. Don't pile repairs on top.

You can't start the game. At the end tell the user where the map is saved: they open it in Brushwork and press **Play in GMod**.

## In the open editor

The user can switch on **AI** in the Brushwork window. Then the same tools work in the map that is open there, and a tool tells you so. In that case:

- Look first with `describe_map` and `take_picture`. Keep what is there unless the user asks for a change.
- Give every `run_script` a `label` in plain words, such as "Stairs down to the cellar". They see it as a step.
- Work in many small steps, so they can follow and take back one of them.
- They may change the map while you work, and a tool then tells you. Look again before you go on. When they took back something of yours, don't build it again without asking.
- When they press Stop, stop. Say what is done and ask what they want.
- They save their own file. `save_map` only puts a copy in the maps folder when the map comes from somewhere else.

## Sizes

One unit is about an inch. X and Y run along the floor, Z is up. Keep big shapes on a grid of 16 or more, and small ones on 8, 4 or 2.

| What | Units |
|---|---|
| Player | 32 wide, 72 tall, 36 ducked. Eyes at 64 |
| Doorway | 48 to 64 wide, 104 to 112 tall |
| Corridor | at least 96 wide, better 128 |
| Ceiling | 128 to 160 in normal rooms, more in halls |
| Room | 256 to 512 across for a small one. Rooms feel smaller in the game than on a plan |
| Wall, floor, ceiling | 16 thick, 8 is the least |
| Step | 8 high and 12 deep. Up to 18 can be walked, higher needs a jump |
| Ramp | not steeper than 45 degrees |
| Jump | 20 high from standing, 56 with duck |
| Railing, cover | 40 to hide a ducked player, 56 to shoot over |
| Window | bottom edge 40 above the floor |
| Whole map | must stay within 16384 of the middle |

## No leaks

A map must be closed like a box: no gap may lead from inside to the empty space around it, or it won't compile properly.

- `map.room` makes a closed room. Its size counts the walls: a room from 0 to 256 with 16 thick walls has its floor at 16 and its ceiling at 240.
- Put rooms wall to wall and cut through both walls with `map.hole`. The hole starts at the height of the floor, not at the bottom of the room.
- Every edge must touch exactly. Use the same numbers, not nearly the same.
- Outdoor areas need a box of `tools/toolsskybox` around them: walls and a ceiling. The game shows sky there. Give each one a thickness of 16.
- Entities and props never close a gap. Neither do `func_detail`, doors or glass. Only plain blocks do.
- Everything you place must be inside. One prop outside or in a wall is a leak.
- When `compile_map` reports a leak, it lists places along the way out. Look there with `take_picture` and close the gap. Never put a big box around the whole map: that hides the leak and makes the map slow.

## Light

- Without lights the map is flat and bright. With too few it is black. Give every room at least one.
- `light`: `_light = "255 235 200 700"` is red, green, blue and strength. Always say how it fades, or it shines equally strong everywhere: `_fifty_percent_distance = "180"` is where it is half as bright, `_zero_percent_distance = "720"` where it ends (about four times as far).
- Half distance: about a third of the room's width. Strength 500 to 900 for a normal room, 300 for a dim one. Put a light about every 300 to 400 units, 24 to 48 below the ceiling, never inside a block.
- Warm light (255 220 180) for lamps, cool (200 220 255) for sky and tubes. One colour per area.
- Give each light a reason: a lamp model or a window next to it.
- `light_spot` points down with `angles = "-90 0 0"` and `pitch = "-90"`.
- Outdoors: one `light_environment` with `_light = "255 240 215 400"`, `_ambient = "170 195 230 120"`, `pitch = "-50"`, `angles = "-50 40 0"`, anywhere inside the map.
- Trust `light: true` pictures for "too dark" and "too bright", not for the exact look. They leave out most light that bounces off walls.

## Looks

- Use three to five textures that fit together: one for floors, one for walls, one for the ceiling, one for trim. Not one texture everywhere.
- Paint floors and ceilings apart from walls: `map.paint(room, texture, "top")` for the floor, `"bottom"` for the ceiling.
- Break up big flat walls: trim along the floor, a frame around each doorway, pillars, beams, a change of height.
- Group props the way people leave them: a table with chairs, crates in a corner, a lamp on a desk. Leave walking paths of 64 free. Turn them a little.
- Props stand on the floor when you use `map.prop` with the floor's height. A prop's size is in `find_assets`.
- Models the user made themselves are in `find_assets` too, with names that start with `models/brushwork/`. You can place them, but only the user can bring in new ones, in the Brushwork window.
- To put a prop on a table or a shelf, place it above and use `map.rest(prop)`. `map.rest(prop, "wall")` pushes it flat against the nearest wall.
- For piles, rubble and knocked over things, place props in the air with a gap between them and use `map.drop(props)`. Look at the picture: another `again` gives another fall.
- Make small blocks into detail with `map.detail()`. Never do that to outer walls.

## Land

- Hills, valleys and grounds outside: `map.land`. Never build them from blocks. With `ready = true` it also gets sky, sun and a player start, so it is a whole map at once.
- Make the land first, then `map.path` for roads and rivers, then `map.sculpt` with `how = "flatten"` where a building goes. Put things on it with `map.ground(vec(x, y, 4000))`: that gives the height there.
- Land does not close a map. It needs sky or walls around it and something below it. `ready = true` does that.
- Players walk up slopes of about 45 degrees and slide down steeper ones. 2048 units take about 10 seconds to walk.
- Buildings on land: let the walls go 32 or more into the ground, so no gap shows on a slope.

## Things players use

- At least one `info_player_start` on the floor, facing into the room (`turn`), with 16 free around it. For servers, 8 or more `info_player_deathmatch` or `info_player_start`.
- Door: a block that fills the doorway, made into `func_door_rotating` or `func_door`. See the examples.
- One thing sets off another with `map.link`: a button opens a door, a lever turns on a lamp. It names what has no name yet. Look up both kinds with `find_assets` first: the exact name lists what each can notice (`when`) and do (`does`). `check_map` says when a link goes to a name that isn't there.
- Things only a link should open need the right boxes: a door with `spawnflags = "0"` doesn't open by hand. Add a sound or a lamp so players see that something happened.
- Look up other kinds with `find_assets`, kind `entity`, then the exact name for all settings.
- For a build map such as gm_flatgrass, leave large open floors.

## When something fails

- An error names the line of your script. Nothing was changed, so fix it and run it again.
- `describe_map` with `ids` shows every side and value of a thing.
- Purple squares: that texture doesn't exist. Search again.
- A prop is missing in the game: `check_map` says which kind it needs.
