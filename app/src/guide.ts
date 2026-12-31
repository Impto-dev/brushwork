// The steps of a first map. Each one is ticked off by looking at the map, so undoing something brings its step back.
import type { MapData } from "./map";
import type { ToolName } from "./viewport/tools";

export interface Step {
  id: string;
  title: string;
  help: string;
  tool?: ToolName;
  done: boolean;
}

/** `start` is how many brushes the map had when it was opened, and `played` whether it ran in the game. */
export function steps(map: MapData | null, did: string[], start: number, played: boolean): Step[] {
  const times = (name: string) => did.filter((d) => d === name).length;
  const count = (fits: (label: string) => boolean) => map?.items.filter((i) => i.kind === "entity" && fits(i.label)).length ?? 0;
  // A map that already had walls when you opened it is past the first steps.
  const rooms = times("Make a room") + Math.floor(start / 6);
  const lights = count((l) => l.startsWith("light"));
  return [
    { id: "room", title: "Draw a room", tool: "room", done: rooms > 0, help: "Drag on the ground. Let go, move up or down for the height, then click." },
    { id: "second", title: "Draw a second room beside it", tool: "room", done: rooms > 1, help: "Start at the edge of the first room. The two snap together." },
    { id: "door", title: "Make a doorway between them", tool: "door", done: times("Make an opening") > 0 || start > 12, help: "Click the wall the two rooms share. It cuts through by itself." },
    { id: "light", title: "Light both rooms", tool: "light", done: lights > 1, help: "Click the floor in each room. The light hangs from the ceiling." },
    { id: "player", title: "Place the player start", tool: "player", done: count((l) => l.startsWith("info_player")) > 0, help: "Click the floor where players should appear." },
    { id: "paint", title: "Paint the walls", tool: "paint", done: times("Set material") > 0, help: "Pick a texture at the bottom, then click walls and floors." },
    { id: "play", title: "Play it in GMod", done: played, help: "Press Play in GMod at the top. The editor builds the map and opens it." },
  ];
}
