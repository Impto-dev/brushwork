import { expect, test } from "vitest";
import { broke, cardName, details, did, filled, said, scrub } from "./log";

const MAP = "C:\\Users\\Jo Smith\\Documents\\Brushwork\\gm_secret base.vmf";

test("a report holds no folders and no names of files", () => {
  for (const [text, out] of [
    [`${MAP} could not be read`, "(map) could not be read"],
    ["Saved gm_secret base. Fine", "Saved (map). Fine"],
    ["Can't open C:\\Users\\Jo Smith\\my things\\a.txt: denied", "Can't open (file): denied"],
    ["At \\\\server\\Jo\\x", "At (file)"],
    ["You saved jo_house.blend. The map shows the new one.", "You saved (file). The map shows the new one."],
    ["at x (http://tauri.localhost/assets/index-a.js:1:20)", "at x (http://tauri.localhost/assets/index-a.js:1:20)"],
  ])
    expect(scrub(text, MAP)).toBe(out);
});

test("the last five steps go along, with the last message and error", () => {
  for (const s of ["open", "addBlock", "move", "delete", "undo", "redo"]) did(s);
  said(`${MAP} is locked`);
  broke(new Error("no such C:\\Users\\Jo Smith\\thing"));
  const facts = { version: "0.1.0", windows: "Windows 11", graphics: "", mode: "Beginner", map: MAP, size: "18 brushes, 6 entities", gmod: true };
  const text = details(facts);
  expect(text).toContain("Last steps: addBlock, move, delete, undo, redo\nLast message: (map) is locked\nError: ");
  expect(text).not.toMatch(/Jo|Smith|secret|Users/);
});

test("a long report is cut to what Windows opens", () => {
  expect(filled("It broke", "a").cut).toBe(false);
  expect(filled("It broke\nbadly", "a").text).toMatch(/^title=It%20broke&body=It%20broke%0Abadly/);
  for (const letter of ["a", "é", "🧱", "\ud800"]) {
    const { text, cut } = filled(letter.repeat(3000), "details");
    expect(cut).toBe(true);
    expect(text.length).toBeLessThanOrEqual(1900);
    expect(decodeURIComponent(text)).toContain("Paste it here");
  }
});

test("the graphics card has a short name", () => {
  expect(cardName("ANGLE (NVIDIA, NVIDIA GeForce RTX 4070 (0x00002786) Direct3D11 vs_5_0 ps_5_0, D3D11)")).toBe("NVIDIA GeForce RTX 4070");
  expect(cardName("ANGLE (Intel, Intel(R) UHD Graphics Direct3D11 vs_5_0, D3D11)")).toBe("Intel(R) UHD Graphics");
  expect(cardName("Other")).toBe("Other");
});
