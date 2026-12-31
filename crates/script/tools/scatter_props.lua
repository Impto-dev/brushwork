tool {
  name = "Scatter props",
  about = "Spreads a prop over an area and turns each one a bit differently.",
  icon = "scatter",
  place = "area",
  tip = "Drag a rectangle where the props should go",
}

setting.model("Prop", "models/props_junk/wood_crate001a.mdl")
setting.number("How many", 12, 1, 300)
setting.number("Space between", 48, 0, 512, 8)
setting.number("Mix", 1, 1, 50)
setting.check("Turn them", true)
setting.check("Can be pushed around", false)

function build(low, high, s)
  math.randomseed(s.Mix)
  local spots = {}

  local function free(spot)
    for _, other in ipairs(spots) do
      local x, y = spot.x - other.x, spot.y - other.y
      if x * x + y * y < s["Space between"] ^ 2 then return false end
    end
    return true
  end

  -- Try random places until there are enough, or it is full.
  for try = 1, s["How many"] * 30 do
    if #spots == s["How many"] then break end
    local spot = vec(
      low.x + math.random() * (high.x - low.x),
      low.y + math.random() * (high.y - low.y),
      low.z
    )
    if free(spot) then table.insert(spots, spot) end
  end

  for _, spot in ipairs(spots) do
    map.prop {
      model = s.Prop,
      at = map.ground(spot + up * 48) or spot,
      turn = s["Turn them"] and math.random(0, 359) or 0,
      pushed = s["Can be pushed around"],
    }
  end
  if #spots < s["How many"] then
    print("Only " .. #spots .. " fit. Make the area bigger or the space between them smaller.")
  end
end
