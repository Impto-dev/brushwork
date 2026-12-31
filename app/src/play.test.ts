import { describe, expect, it } from "vitest";
import { classes, mapOf, thing } from "./linkmap";
import { Playing } from "./play";

const play = (...items: ReturnType<typeof thing>[]) => new Playing(mapOf(...items), classes, () => 0.5);
const texts = (p: Playing) => p.log.map((h) => h.text);
/** Slides up: 100 high with 1 left, so 99 units at 100 a second. */
const DOOR = { movedir: "-90 0 0", speed: 100, wait: -1, lip: 1 };
const BUTTON = { spawnflags: 1025, wait: 1 };

describe("playing it out", () => {
  it("opens the door, lights the lamp and closes it again", () => {
    const p = play(
      thing(1, "func_button", "", [["OnPressed", "gate,Open,,0,-1"], ["OnPressed", "lamp,TurnOn,,0,-1"]], BUTTON),
      thing(2, "func_door", "gate", [["OnFullyOpen", "gate,Close,,5,-1"]], DOOR),
      thing(3, "light", "lamp", [], { spawnflags: 1 }),
    );
    expect(p.signs()).toEqual([{ key: 2, text: "Shut", good: false }, { key: 3, text: "Off", good: false }]);
    p.click(1);
    expect(texts(p)).toEqual(["You pressed the button", "Gate starts to open", "Lamp turns on"]);
    p.advance(0.5);
    const [half] = p.poses();
    expect(half.by[2]).toBeCloseTo(50);
    expect(Math.abs(half.by[0])).toBeLessThan(0.001);
    p.advance(0.5);
    expect(p.log.at(-1)).toMatchObject({ text: "Gate is open", kind: "did" });
    expect(p.log.at(-1)!.time).toBeCloseTo(0.99);
    expect(p.coming()).toMatchObject([{ text: "gate closes" }]);
    p.advance(20);
    const last = p.log.slice(-2);
    expect(last.map((h) => h.text)).toEqual(["Gate starts to close", "Gate is shut"]);
    expect(last[0].time).toBeCloseTo(5.99);
    expect(p.poses()).toEqual([]);
  });

  it("gives the same answer however time is cut up", () => {
    const run = (step: number) => {
      const p = play(thing(1, "func_button", "", [["OnPressed", "gate,Toggle,,0.3,-1"]], BUTTON), thing(2, "func_door", "gate", [["OnFullyOpen", "relay,Trigger,,1,-1"]], { ...DOOR, wait: 2 }), thing(3, "logic_relay", "relay", [["OnTrigger", "gate,Lock,,0,-1"]]));
      p.click(1);
      for (let t = 0; t < 8 - 1e-9; t += step) p.advance(step);
      return p.log.map((h) => `${h.time.toFixed(3)} ${h.text}`);
    };
    expect(run(1 / 64)).toEqual(run(8));
    expect(run(8).length).toBeGreaterThan(4);
  });

  it("works only as often as it should", () => {
    const p = play(thing(1, "func_button", "", [["OnPressed", "n,Add,2,0,2"]], BUTTON), thing(2, "math_counter", "n", [["OnHitMax", "lamp,TurnOn,,0,-1"]], { max: 4 }), thing(3, "light", "lamp", [], { spawnflags: 1 }));
    p.click(1);
    p.click(1);
    expect(p.log.at(-1)!.text).toBe("The button is not ready yet");
    for (let i = 0; i < 3; i++) p.advance(1.1), p.click(1);
    expect(texts(p).filter((t) => t.startsWith("N is at"))).toEqual(["N is at 2", "N is at 4"]);
    expect(texts(p)).toContain("Lamp turns on");
  });

  it("notices walking in, and keeps going off while you stand there", () => {
    const p = play(thing(1, "trigger_multiple", "", [["OnStartTouch", "a,TurnOn,,0,-1"], ["OnTrigger", "n,Add,1,0,-1"], ["OnEndTouch", "a,TurnOff,,0,-1"]], { spawnflags: 1, wait: 1 }), thing(2, "light", "a", [], { spawnflags: 1 }), thing(3, "math_counter", "n"));
    p.click(1);
    p.advance(2.5);
    expect(p.signs().find((s) => s.key === 3)!.text).toBe("3");
    p.click(1);
    p.advance(5);
    expect(p.signs().find((s) => s.key === 3)!.text).toBe("3");
    expect(p.signs().find((s) => s.key === 2)!.text).toBe("Off");
  });

  it("lets a zone go off again and again while you stand in it", () => {
    const p = play(thing(1, "trigger_multiple", "", [["OnTrigger", "n,Add,1,0,-1"]], { spawnflags: 1, wait: 1 }), thing(2, "math_counter", "n"));
    p.advance(0.7123);
    p.click(1);
    // In small and uneven steps, as it goes on screen.
    for (let i = 0; i < 1000; i++) p.advance(0.0166 + (i % 7) * 0.0001);
    expect(p.stuck).toBe(false);
    expect(Number(p.signs().find((s) => s.key === 2)!.text)).toBe(17);
  });

  it("starts by itself with the map and with timers", () => {
    const p = play(thing(1, "logic_auto", "", [["OnMapSpawn", "a,TurnOn,,1,-1"]]), thing(2, "light", "a", [["x", ""]], { spawnflags: 1 }), thing(3, "logic_timer", "", [["OnTimer", "a,Toggle,,0,-1"]], { refiretime: 2 }));
    p.advance(1.5);
    expect(p.signs()[0].text).toBe("On");
    p.advance(1);
    expect(p.signs()[0].text).toBe("Off");
  });

  it("says why nothing happened", () => {
    const p = play(
      thing(1, "func_button", "", [["OnPressed", "nobody,Open,,0,-1"], ["OnPressed", "horn,PlaySound,,0,-1"], ["OnPressed", "steam,TurnOn,,0,-1"], ["OnPressed", "gate,Open,,0,-1"]], BUTTON),
      thing(2, "ambient_generic", "horn", [], { spawnflags: 48 }),
      thing(3, "env_steam", "steam"),
      thing(4, "func_door", "gate", [], { ...DOOR, spawnflags: 2048 }),
    );
    p.click(1);
    expect(p.log.slice(1).map((h) => [h.text, h.kind])).toEqual([["Nothing is called nobody", "nothing"], ["Horn does nothing", "nothing"], ["Steam turns on", "game"], ["Gate is locked, so it stays shut", "nothing"]]);
  });

  it("stops when two things keep setting each other off", () => {
    const p = play(thing(1, "func_button", "", [["OnPressed", "a,Trigger,,0,-1"]], BUTTON), thing(2, "logic_relay", "a", [["OnTrigger", "b,Trigger,,0,-1"]]), thing(3, "logic_relay", "b", [["OnTrigger", "a,Trigger,,0,-1"]]));
    p.click(1);
    expect(p.stuck).toBe(true);
    expect(p.log.at(-1)!.text).toMatch(/round and round/);
  });

  it("turns doors around their hinge", () => {
    const p = play({ ...thing(1, "prop_door_rotating", "", [], { speed: 90, distance: 90, returndelay: -1 }), origin: [10, 20, 0] });
    p.click(1);
    p.advance(0.5);
    expect(p.poses()[0].turn).toEqual({ about: [10, 20, 0], axis: [0, 0, 1], angle: 45 });
  });
});
