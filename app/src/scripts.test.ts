import { expect, it } from "vitest";
import { isScript, isScriptFile, indent, lineOf, say, valuesFor, words, type ScriptTool } from "./scripts";

const report = { name: "A", brushes: 0, entities: 0, changed: 0, log: [], ms: 1 };

it("says what a script does in plain words", () => {
  expect(say(report)).toBe("This changes nothing.");
  expect(say({ ...report, brushes: 1 })).toBe("Makes 1 block. One undo removes it all.");
  expect(say({ ...report, brushes: 1200, entities: 2, changed: 1 })).toBe("Makes 1,200 blocks and 2 entities and changes 1 thing. One undo removes it all.");
  expect([lineOf("Line 12: no"), lineOf("no Line 3: x")]).toEqual([12, 0]);
});

it("colours code without changing it", () => {
  const code = 'local a = "x\\"y" -- note "z"\n--[[ long\nnote ]] map.block { from = 0x1F, to = 1.5e3 }\nlocal s = [[a\nb]] "open';
  const all = words(code);
  expect(all.map((w) => w[0]).join("")).toBe(code);
  const kinds = (k: string) => all.filter((w) => w[1] === k).map((w) => w[0]);
  expect(kinds("text")).toEqual(['"x\\"y"', "[[a\nb]]", '"open']);
  expect(kinds("note")).toEqual(['-- note "z"', "--[[ long\nnote ]]"]);
  expect(kinds("number")).toEqual(["0x1F", "1.5e3"]);
  expect(kinds("ours")).toEqual(["map"]);
});

it("keeps the code lined up", () => {
  const put = (code: string, r: ReturnType<typeof indent>) => code.slice(0, r.from) + r.text + code.slice(r.to);
  const loop = "  for i = 1, 3 do";
  expect(put(loop, indent(loop, loop.length, loop.length, "enter"))).toBe(`${loop}\n    `);
  expect(put("  a()", indent("  a()", 5, 5, "enter"))).toBe("  a()\n  ");
  const two = "a\n\n  b\nc";
  const deeper = indent(two, 0, 6, "in");
  expect(put(two, deeper)).toBe("  a\n\n    b\nc");
  expect(deeper.select).toEqual([2, 10]);
  expect(put(two, indent(two, 4, 4, "out"))).toBe("a\n\nb\nc");
});

it("drops settings a script no longer has", () => {
  const tool = { settings: [{ name: "A", kind: "number", default: 1, low: 0, high: 9, step: 1 }] } as unknown as ScriptTool;
  expect(valuesFor(tool, { A: 4, B: 2 })).toEqual({ A: 4 });
  expect(valuesFor(tool, { A: "text" })).toEqual({});
});

it("knows a pasted script from other text", () => {
  expect(isScript('tool {\n  name = "A",\n}\nfunction build(at, s) end')).toBe(true);
  expect(isScript('```lua\n-- A bridge\nfunction build(at, s) end\n```')).toBe(true);
  expect(isScript("I want to build a function room")).toBe(false);
  expect(isScript("https://steamcommunity.com/sharedfiles/filedetails/?id=1")).toBe(false);
  expect([isScriptFile("C:/a/Bridge.LUA"), isScriptFile("a.lua.txt")]).toEqual([true, false]);
});
