# Runs inside Blender, without its window. Writes what is visible as glTF.
import sys

import bpy

out, notes, *files = sys.argv[sys.argv.index("--") + 1 :]
said = []
plain = []

if files:
    bpy.ops.wm.read_factory_settings(use_empty=True)
    if hasattr(bpy.ops.wm, "fbx_import"):
        bpy.ops.wm.fbx_import(filepath=files[0])
    else:
        bpy.ops.import_scene.fbx(filepath=files[0])


def colors_before(socket, depth=0):
    """Colours in the nodes that lead to this socket."""
    if depth > 12:
        return []
    if not socket.is_linked:
        return [tuple(socket.default_value)[:3]] if socket.type == "RGBA" else []
    node = socket.links[0].from_node
    if node.type == "VALTORGB":
        return [tuple(e.color)[:3] for e in node.color_ramp.elements]
    if node.type == "RGB":
        return [tuple(node.outputs[0].default_value)[:3]]
    return [c for s in node.inputs if s.enabled for c in colors_before(s, depth + 1)]


def finds_picture(socket, depth=0):
    if depth > 12 or not socket.is_linked:
        return None
    node = socket.links[0].from_node
    if node.type == "TEX_IMAGE":
        return node.image
    for s in node.inputs:
        if s.type == "RGBA" and (image := finds_picture(s, depth + 1)):
            return image
    return None


# Patterns that Blender works out itself are not pictures, so they can't come along.
for m in bpy.data.materials:
    tree = m.node_tree
    if not m.users or not tree:
        continue
    for node in [n for n in tree.nodes if n.type == "BSDF_PRINCIPLED"]:
        base = node.inputs["Base Color"]
        if not base.is_linked:
            continue
        image = finds_picture(base)
        if image is None:
            colors = colors_before(base) or [tuple(m.diffuse_color)[:3]]
            middle = [sum(c[i] for c in colors) / len(colors) for i in range(3)]
            for link in list(base.links):
                tree.links.remove(link)
            base.default_value = (*middle, 1)
            plain.append(m.name)
        elif not image.has_data and not image.packed_file and image.size[0] == 0:
            said.append(f"The picture of {m.name} is missing.")
        elif base.links[0].from_node.type != "TEX_IMAGE":
            # Mixed with something else. The picture alone comes closest.
            node_with = next(n for n in tree.nodes if n.type == "TEX_IMAGE" and n.image == image)
            tree.links.new(node_with.outputs["Color"], base)
            said.append(f"{m.name} mixes several things. Only its picture came along.")

if len(plain) == 1:
    said.append(f"{plain[0]} is a pattern Blender works out itself, so it became one colour. Bake it to a picture to keep it.")
elif plain:
    said.append(f"{', '.join(plain[:-1])} and {plain[-1]} are patterns Blender works out itself, so each became one colour. Bake them to pictures to keep them.")

wanted = {
    "filepath": out,
    "export_format": "GLB",
    "use_visible": True,
    "export_apply": True,
    "export_animations": False,
    "export_skins": False,
    "export_morph": False,
    "export_cameras": False,
    "export_lights": False,
    "export_gn_mesh": True,
}
known = bpy.ops.export_scene.gltf.get_rna_type().properties.keys()
bpy.ops.export_scene.gltf(**{k: v for k, v in wanted.items() if k in known})
with open(notes, "w", encoding="utf-8") as f:
    f.write("\n".join(said))
