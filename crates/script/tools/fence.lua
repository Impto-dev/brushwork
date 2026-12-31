tool {
  name = "Fence along a line",
  about = "Posts with rails between them. It follows the ground.",
  icon = "fence",
  place = "line",
  tip = "Drag a line where the fence should go",
}

setting.number("Height", 64, 16, 256, 4)
setting.number("Between posts", 96, 32, 512, 8)
setting.number("Post size", 8, 2, 32, 1)
setting.number("Rails", 2, 0, 8)
setting.texture("Texture", "wood/woodfloor005a")

function build(from, to, s)
  local line = to - from
  local long = math.sqrt(line.x * line.x + line.y * line.y)
  if long < s["Post size"] * 2 then error("Drag a longer line.", 0) end

  local ahead = line / long
  local aside = vec(-ahead.y, ahead.x)
  local parts = math.max(1, math.floor(long / s["Between posts"] + 0.5))
  local half = s["Post size"] / 2

  -- Where each post stands. It looks for the ground from a bit higher up.
  local feet = {}
  for i = 0, parts do
    local spot = from + line * (i / parts)
    feet[i] = map.ground(spot + up * 48) or spot
  end

  for i = 0, parts do
    local a, b = ahead * half, aside * half
    map.shape {
      points = { feet[i] - a - b, feet[i] + a - b, feet[i] + a + b, feet[i] - a + b },
      by = up * s.Height,
      texture = s.Texture,
    }
  end

  local tall = math.min(6, s.Height / (s.Rails + 1) / 2)
  local thin = aside * (half / 2)
  for i = 1, parts do
    for r = 1, s.Rails do
      local lift = up * (s.Height * r / (s.Rails + 1))
      -- Rails end where the posts begin.
      local a = feet[i - 1] + ahead * half + lift
      local b = feet[i] - ahead * half + lift
      map.shape {
        points = { a - thin, a + thin, b + thin, b - thin },
        by = up * tall,
        texture = s.Texture,
      }
    end
  end
  map.detail()
end
