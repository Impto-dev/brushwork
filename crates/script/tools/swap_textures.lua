tool {
  name = "Swap textures",
  about = "Changes one texture into another on what is selected, or in the whole map.",
  icon = "swap",
  place = "selection",
  tip = "Pick both textures on the right",
}

setting.texture("Change this")
setting.texture("Into this")

function build(things, s)
  if not s["Change this"] or not s["Into this"] then
    error("Pick both textures first.", 0)
  end
  if #things == 0 then things = map.all() end
  local count = map.swap(s["Change this"], s["Into this"], things)
  if count == 0 then error("That texture is not used here.", 0) end
end
