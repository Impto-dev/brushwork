tool {
  name = "Spiral stairs",
  about = "A staircase that winds around a pole.",
  icon = "spiral",
  tip = "Click where the stairs should go",
}

setting.number("Steps", 20, 3, 64)
setting.number("Height", 160, 32, 1024, 8)
setting.number("Width", 128, 48, 512, 8)
setting.number("Goes around", 360, 90, 1440, 15)
setting.number("Facing", 0, 0, 345, 15)
setting.check("Other way around", false)
setting.check("Pole in the middle", true)
setting.texture("Texture", "wood/woodfloor005a")

function build(at, s)
  local rise = s.Height / s.Steps
  local turn = s["Goes around"] / s.Steps
  if s["Other way around"] then turn = -turn end
  -- Steps start inside the pole, so there is no gap.
  local pole = 12

  for i = 1, s.Steps do
    map.wedge {
      at = at + up * rise * (i - 1),
      from = s.Facing + turn * (i - 1),
      to = s.Facing + turn * i,
      radius = s.Width,
      inner = s["Pole in the middle"] and pole - 4 or pole,
      tall = rise,
      texture = s.Texture,
    }
  end
  if s["Pole in the middle"] then
    map.pillar { at = at, radius = pole, tall = s.Height + 40, texture = s.Texture }
  end
  map.detail()

  -- Players can climb 18 units at once.
  if rise > 18 then
    print("These steps are too high to walk up. Use more steps.")
  end
end
