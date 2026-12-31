tool {
  name = "Arch",
  about = "A round arch on two legs, for a gate or a bridge.",
  icon = "arch",
  tip = "Click where the arch should stand",
}

setting.number("Width", 160, 48, 1024, 8)
setting.number("Legs", 64, 0, 512, 8)
setting.number("Thickness", 24, 8, 256, 8)
setting.number("Depth", 32, 8, 512, 8)
setting.number("Smoothness", 12, 4, 32, 2)
setting.number("Facing", 0, 0, 345, 15)
setting.texture("Texture", "brick/brickfloor001a")

function build(at, s)
  local inner = s.Width / 2
  local outer = inner + s.Thickness
  local back = vec(0, s.Depth, 0)
  local start = at - back / 2

  -- A point on a half circle that stands on the legs.
  local function on(radius, part)
    local a = math.pi * part / s.Smoothness
    return start + vec(math.cos(a) * radius, 0, s.Legs + math.sin(a) * radius)
  end

  for i = 1, s.Smoothness do
    map.shape {
      points = { on(inner, i - 1), on(outer, i - 1), on(outer, i), on(inner, i) },
      by = back,
      texture = s.Texture,
    }
  end
  if s.Legs > 0 then
    for _, side in ipairs { -1, 1 } do
      map.block {
        from = start + vec(side * inner, 0, 0),
        to = start + vec(side * outer, s.Depth, s.Legs),
        texture = s.Texture,
      }
    end
  end
  map.turn(map.detail(), s.Facing, at)
end
