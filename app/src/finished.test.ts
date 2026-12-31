import { expect, test } from "vitest";
import { isFinished, isLink, reached, stepsFor, type Seen } from "./finished";

test("knows links to Workshop pages", () => {
  for (const right of ["https://steamcommunity.com/sharedfiles/filedetails/?id=3833076181", " steamcommunity.com/workshop/filedetails/?l=german&id=3833076181#x", "3833076181"]) expect(isLink(right), right).toBe(true);
  for (const wrong of ["", "12", "gm_house", "https://steamcommunity.com/id/3833076181", "https://example.com/?id=3833076181"]) expect(isLink(wrong), wrong).toBe(false);
});

test("knows finished maps", () => {
  expect(["a.bsp", "C:/x/B.GMA"].every(isFinished)).toBe(true);
  expect(["a.vmf", "a.bsp.vmf"].some(isFinished)).toBe(false);
});

test("lists only the steps that are needed", () => {
  const tool = { name: "", maker: "", about: "", download: 1, disk: 1 };
  const item = { number: "1", title: "", size: 1, picture: null, here: false };
  const ids = (seen: Seen, files = false) => stepsFor(seen, files).map(([id]) => id);
  expect(ids({ item, needs: [tool] })).toEqual(["tool", "download", "blocks", "files"]);
  expect(ids({ item: { ...item, here: true }, needs: [] })).toEqual(["blocks", "files"]);
  expect(ids({ item: null, needs: [] }, true)).toEqual(["files"]);
  // Fetching the second program does not take back what is done.
  const steps = stepsFor({ item, needs: [tool] }, false);
  expect(reached(steps, "tool", 1)).toBe(1);
  expect(reached(steps, "blocks", 1)).toBe(2);
});
