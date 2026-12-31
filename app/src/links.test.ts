import { describe, expect, it } from "vitest";
import { addLink, addNew, aimLink, canDo, changeLink, doing, doesWords, dropLinks, mainWhen, problems, readLinks, rename, whenSentence, Wiring, writeLink } from "./links";
import { classes, mapOf, thing } from "./linkmap";

const button = thing(1, "func_button", "go", [["OnPressed", "gate,Open,,0,-1"], ["OnPressed", "lamp,TurnOn,,0.5,1"]]);
const door = thing(2, "func_door", "gate", [["OnFullyOpen", "!self,Close,,5,-1"]]);
const lamp = thing(3, "light", "lamp");
const wiring = (...items: ReturnType<typeof thing>[]) => new Wiring(mapOf(...items), classes);

describe("links", () => {
  it("reads and writes both kinds of map file", () => {
    for (const split of [",", "\x1b"]) {
      const text = ["lamp", "TurnOn", "", "0.5", "1"].join(split);
      const [l] = readLinks(thing(1, "func_button", "", [["OnPressed", text]]));
      expect(l).toMatchObject({ to: "lamp", does: "TurnOn", value: "", wait: 0.5, times: 1 });
      expect(writeLink(l)).toEqual(["OnPressed", text]);
    }
    // The file has no way to write these inside a part.
    const [l] = readLinks(button);
    expect(writeLink({ ...l, value: 'a,b"c' })[1]).toBe("gate,Open,a b'c,0,-1");
  });

  it("knows who a link reaches", () => {
    const w = wiring(button, door, lamp, thing(4, "light", "lamp_b"), thing(5, "func_button", "", [["OnPressed", "LAMP*,Toggle,,0,-1"]]));
    expect(w.reached(w.from(5)[0]).map((i) => i.key)).toEqual([3, 4]);
    expect(w.reached(w.from(2)[0]).map((i) => i.key)).toEqual([2]);
    expect(w.into(2).map((l) => l.from)).toEqual([1, 2]);
    // A kind of thing works as a name too.
    const all = wiring(door, lamp, thing(5, "func_button", "", [["OnPressed", "light,Toggle,,0,-1"]]));
    expect(all.reached(all.from(5)[0]).map((i) => i.key)).toEqual([3]);
    expect(problems(all)).toEqual([]);
  });

  it("says it in plain words", () => {
    expect(whenSentence(button, "OnPressed")).toBe("go is pressed");
    expect(whenSentence({ ...button, name: "" }, "OnPressed")).toBe("the button is pressed");
    expect(whenSentence(thing(9, "trigger_multiple", ""), "OnStartTouch")).toBe("someone walks in");
    expect(whenSentence(door, "OnSomethingNew")).toBe("gate something new");
    expect(doing(doesWords("func_door", "Toggle"))).toBe("opens or closes");
    expect(doing(doesWords("light", "Toggle"))).toBe("switches on or off");
    expect(doing(doesWords("logic_relay", "Trigger"))).toBe("goes off");
    expect(doing(doesWords("ambient_generic", "PlaySound"))).toBe("plays");
  });

  it("puts what people use first", () => {
    const w = wiring(button, door, lamp);
    expect(canDo(w, door).all.slice(0, 3).map((c) => c.name)).toEqual(["Open", "Close", "Toggle"]);
    expect(mainWhen(w, button)).toBe("OnPressed");
    expect(mainWhen(w, lamp)).toBeNull();
  });

  it("finds links that can't work, and what was meant", () => {
    const bad = (when: string, text: string) => problems(wiring(thing(1, "func_button", "go", [[when, text]]), door, lamp));
    expect(bad("OnPressed", "gat,Open,,0,-1")[0]).toMatchObject({ text: "Nothing is called gat", fix: { to: "gate" } });
    expect(bad("OnPressed", "banana,Open,,0,-1")[0].fix).toBeNull();
    expect(bad("OnPresed", "gate,Open,,0,-1")[0].fix).toEqual({ when: "OnPressed" });
    expect(bad("OnPressed", "gate,Opn,,0,-1")[0].fix).toEqual({ does: "Open" });
    expect(bad("OnPressed", ",Open,,0,-1")[0].text).toBe("A link of go goes nowhere");
    for (const fine of ["gate,open,,0,-1", "gate,Kill,,0,-1", "!activator,Ignite,,0,-1", "lamp*,TurnOn,,0,-1"]) expect(bad("OnPressed", fine)).toEqual([]);
    // Names from a copied map are not known here.
    expect(problems(wiring(thing(1, "func_button", "go", [["OnPressed", "copy-door,Open,,0,-1"]]), thing(2, "func_instance", "")))).toEqual([]);
  });

  it("gives things a name when a link needs one", () => {
    const plain = thing(4, "func_door", "");
    const w = wiring(button, thing(5, "func_door", "door_1"), plain);
    expect(addLink(w, { from: 1, when: "OnPressed", to: plain, does: "Open", wait: 2 })).toEqual({
      do: "link",
      list: [{ key: 4, name: "door_2" }, { key: 1, outputs: [...button.outputs, ["OnPressed", "door_2,Open,,2,-1"]] }],
    });
    expect(addLink(w, { from: 1, when: "OnPressed", to: button, does: "Lock" })).toMatchObject({ list: [{ outputs: [[], [], ["OnPressed", "!self,Lock,,0,-1"]].map((o, i) => (i < 2 ? button.outputs[i] : o)) }] });
  });

  it("changes, moves and drops links", () => {
    const w = wiring(button, door, lamp);
    const [first, second] = w.from(1);
    expect(changeLink(w, first, { wait: 3 })).toEqual({ do: "link", list: [{ key: 1, outputs: [["OnPressed", "gate,Open,,3,-1"], button.outputs[1]] }] });
    expect(changeLink(w, first, { from: 2, when: "OnOpen" })).toEqual({
      do: "link",
      list: [{ key: 1, outputs: [button.outputs[1]] }, { key: 2, outputs: [door.outputs[0], ["OnOpen", "gate,Open,,0,-1"]] }],
    });
    expect(dropLinks(w, [first, second, w.from(2)[0]])).toEqual({ do: "link", list: [{ key: 1, outputs: [] }, { key: 2, outputs: [] }] });
    // A lamp can't open, so it does the first thing it can.
    expect(aimLink(w, first, lamp)).toMatchObject({ list: [{ outputs: [["OnPressed", "lamp,TurnOn,,0,-1"], button.outputs[1]] }] });
  });

  it("keeps links when something gets another name", () => {
    expect(rename(wiring(button, door, lamp), door, "front")).toEqual({
      do: "link",
      list: [{ key: 1, outputs: [["OnPressed", "front,Open,,0,-1"], button.outputs[1]] }, { key: 2, name: "front" }],
    });
    // The other one still has the old name.
    expect(rename(wiring(button, door, thing(6, "func_door", "gate")), door, "front")).toEqual({ do: "link", list: [{ key: 2, name: "front" }] });
  });

  it("adds a sound in one step", () => {
    const c = addNew(wiring(button), button, "OnPressed", "sound");
    expect(c).toMatchObject({ do: "all", list: [{ do: "addEntity", class: "ambient_generic" }, { do: "link", list: [{ key: 1 }] }] });
    expect(JSON.stringify(c)).toContain("sound_1,PlaySound,,0,-1");
  });
});
