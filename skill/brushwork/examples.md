## Examples

Two rooms with a doorway, floors, light and a player start:

```lua
local floor, wall, roof = "wood/woodfloor005a", "plaster/plasterwall030a", "plaster/plasterceiling003a"
-- Rooms count their walls: this floor is at 16 and the ceiling at 176.
local a = map.room { from = vec(0, 0, 0), to = vec(384, 320, 192), wall = 16, texture = wall }
local b = map.room { from = vec(384, 0, 0), to = vec(704, 320, 192), wall = 16, texture = wall }
for _, room in { a, b } do
  map.paint(room, floor, "top")
  map.paint(room, roof, "bottom")
end
-- Goes through both walls: they meet at x = 384.
map.hole { from = vec(360, 128, 16), to = vec(408, 192, 124) }
map.entity { class = "info_player_start", at = vec(80, 160, 17), turn = 0 }
for _, at in { vec(192, 160, 144), vec(544, 160, 144) } do
  map.entity { class = "light", at = at, values = {
    _light = "255 235 200 700", _fifty_percent_distance = "180", _zero_percent_distance = "720",
  } }
end
```

A door that swings open in that doorway. It turns around its `origin`, so that goes at the hinge:

```lua
local door = map.block { from = vec(380, 129, 17), to = vec(388, 191, 123), texture = "wood/wooddoor002a" }
-- The picture of a door has to cover it exactly.
map.fit(door)
local e = map.tie("func_door_rotating", { door })
map.set(e, { origin = "384 129 70", distance = "90", speed = "120", wait = "3", spawnflags = "256" })
```

A door in that doorway that only opens with the button beside it, and a lamp that comes on:

```lua
local block = map.block { from = vec(380, 129, 17), to = vec(388, 191, 123), texture = "wood/wooddoor002a" }
map.fit(block)
local door = map.tie("func_door_rotating", { block })
-- Without 256 players can't open it by hand.
map.set(door, { origin = "384 129 70", distance = "90", speed = "120", wait = "3", spawnflags = "0" })
local lamp = map.entity { class = "light", at = vec(384, 160, 150), values = { _light = "255 220 160 200", spawnflags = "1" } }
local b = map.block { from = vec(364, 200, 56), to = vec(368, 212, 68), texture = "metal/metalwall001a" }
local button = map.tie("func_button", { b })
-- 1024: players press it with E. 1: it doesn't move when pressed.
map.set(button, { spawnflags = "1025", wait = "3" })
map.link { from = button, when = "OnPressed", to = door, does = "Open" }
map.link { from = button, when = "OnPressed", to = lamp, does = "TurnOn" }
map.link { from = door, when = "OnFullyClosed", to = lamp, does = "TurnOff" }
```

Trim along a wall, a pillar, and stairs of 8 high steps:

```lua
map.block { from = vec(16, 16, 16), to = vec(368, 20, 24), texture = "wood/woodwall009a" }
map.pillar { at = vec(80, 260, 16), radius = 16, tall = 160, sides = 12, texture = "concrete/concretefloor001a" }
map.detail()
map.stairs { from = vec(224, 240, 16), to = vec(320, 304, 80), up = "x", texture = "wood/woodfloor005a" }
```

Props on the floor, turned a little:

```lua
map.prop { model = "models/props_c17/furnituretable001a.mdl", at = vec(200, 100, 16) }
map.prop { model = "models/props_c17/furniturechair001a.mdl", at = vec(200, 60, 16), turn = 85 }
```

Hills to walk on, with sky, sun and a player start, a road, a level spot for a building and a tree beside the road:

```lua
map.land { shape = "hills", width = 4096, height = 512, seed = 3, ready = true }
map.path { points = { vec(-1800, -900, 0), vec(-400, -200, 0), vec(500, 300, 0), vec(1800, 200, 0) }, width = 224, soft = 192 }
local spot = map.ground(vec(600, 900, 4000))
map.sculpt { how = "flatten", at = { spot, spot, spot }, size = 1100, strength = 1 }
map.prop { model = "models/props_foliage/tree_deciduous_01a.mdl", at = map.ground(vec(-400, 100, 4000)) - up * 8 }
```

Flat outdoor ground with sky around it:

```lua
local s = 1024
map.block { from = vec(-s, -s, -16), to = vec(s, s, 0), texture = "nature/grassfloor002a" }
local sky = "tools/toolsskybox"
map.block { from = vec(-s, -s, 768), to = vec(s, s, 784), texture = sky }
map.block { from = vec(-s - 16, -s, -16), to = vec(-s, s, 784), texture = sky }
map.block { from = vec(s, -s, -16), to = vec(s + 16, s, 784), texture = sky }
map.block { from = vec(-s, -s - 16, -16), to = vec(s, -s, 784), texture = sky }
map.block { from = vec(-s, s, -16), to = vec(s, s + 16, 784), texture = sky }
map.entity { class = "light_environment", at = vec(0, 0, 512), values = { _light = "255 240 215 400", _ambient = "170 195 230 120", pitch = "-50", angles = "-50 40 0" } }
```
