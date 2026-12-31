import { expect, test } from "vitest";
import { alsoNeeded, chosen, megabytes, news, plain, titleFor, type Group, type Known } from "./share";

const group = (whose: Group["whose"], id: string, files: string[] = [id]): Group => ({ id, whose, name: id, number: null, what: "", files, size: 1, keys: [] });
const all = [group("own", "textures", ["a.vtf", "b.vtf"]), group("own", "sounds", ["c.wav"]), group("workshop", "props", ["d.mdl", "d.sw.vtx"]), group("game", "css"), group("server", "server")];
const known: Known = { number: "1", title: "", tags: [], with: ["textures", "props"], left: [], when: 5, files: { "maps/x.bsp": 9, "a.vtf": 1, "old.vtf": 1, "d.mdl": 1 } };

test("other people's files stay out until you choose them", () => {
  expect(chosen(all, null)).toEqual(["textures", "sounds"]);
  expect(alsoNeeded(all, ["textures"]).map((g) => g.id)).toEqual(["props"]);
});

test("the last choice is kept, and new kinds of files go along", () => {
  expect(chosen(all, known)).toEqual(["textures", "sounds", "props"]);
  expect(chosen(all, { ...known, left: ["sounds"] })).toEqual(["textures", "props"]);
});

test("says what is different from the last upload", () => {
  expect(news(all, ["textures", "props"], known)).toBe("1 new file, 1 gone");
  expect(news([all[0]], ["textures"], { ...known, files: { "a.vtf": 1 } })).toBe("1 new file");
  expect(news([all[0]], ["textures"], { ...known, files: { "a.vtf": 1, "b.vtf": 1 } })).toBe("The same files");
});

test("names, sizes and letters", () => {
  expect(titleFor("gm_abandoned_house")).toBe("Abandoned House");
  expect(titleFor("gm")).toBe("Gm");
  expect([200, 300_000, 18_900_000].map(megabytes)).toEqual(["1 KB", "0.3 MB", "18 MB"]);
  expect([plain("Fixed the door.\nMore light"), plain("Größer")]).toEqual([true, false]);
});
