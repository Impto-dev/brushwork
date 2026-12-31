-- A new tool. Change something and watch the map.
tool {
  name = "My tool",
  about = "Stacks blocks on top of each other.",
  tip = "Click where it should go",
}

-- Each setting becomes a slider or a button on the right.
setting.number("Blocks", 5, 1, 20)
setting.number("Size", 64, 8, 256, 8)
setting.texture("Texture")

-- Runs when you point at the map. "at" is the spot, "s" holds the settings.
function build(at, s)
  for i = 1, s.Blocks do
    local size = s.Size * (1 - (i - 1) / s.Blocks / 2)
    local corner = at + vec(-size / 2, -size / 2, (i - 1) * s.Size)
    map.block {
      from = corner,
      to = corner + vec(size, size, s.Size),
      texture = s.Texture,
    }
  end
end
