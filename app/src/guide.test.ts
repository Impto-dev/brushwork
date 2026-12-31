import { expect, it } from "vitest";
import { steps } from "./guide";
import type { MapData } from "./map";

const map = (...labels: string[]) => ({ items: labels.map((label) => ({ kind: "entity", label })) }) as unknown as MapData;
const next = (m: MapData | null, did: string[] = [], start = 0, played = false) => steps(m, did, start, played).find((s) => !s.done)?.id;

it("walks through a first map in order", () => {
  const [room, door] = ["Make a room", "Make an opening"];
  expect(next(null)).toBe("room");
  expect(next(map(), [room])).toBe("second");
  expect(next(map(), [room, room])).toBe("door");
  expect(next(map(), [room, room, door])).toBe("light");
  expect(next(map("light"), [room, room, door])).toBe("light");
  expect(next(map("light", "light"), [room, room, door])).toBe("player");
  expect(next(map("light", "light", "info_player_start"), [room, room, door])).toBe("paint");
  expect(next(map("light", "light", "info_player_start"), [room, room, door, "Set material"])).toBe("play");
  expect(next(map("light", "light", "info_player_start"), [room, room, door, "Set material"], 0, true)).toBeUndefined();
});

it("does not start over in a map that already has rooms", () => expect(next(map("light", "light"), [], 16)).toBe("player"));
