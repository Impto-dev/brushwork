import { expect, test } from "vitest";
import { after, countedIn, doingText, fewest, isBig, isTried, tooMuch, type Fit } from "./fit";
import { roomNow, type Room } from "./room";

const room = (corners: number): Room => ({ counts: [{ what: "corners", used: corners, most: 1000 }], groups: [], small: [], idle: [] });
const piece = (corners: number, key: number) => ({ name: "brick/wall", count: 1, corners, keys: [key] });
const fit: Fit = { fits: false, corners: 1100, most: 1000, counted: [], pieces: [piece(80, 1), piece(50, 2), piece(20, 3)], enough: 2 };

test("only a big map is counted by itself", () => {
  expect([isBig(room(499)), isBig(room(500))]).toEqual([false, true]);
});

test("picks the fewest, and knows what was tried", () => {
  expect([...fewest(fit)]).toEqual([0, 1]);
  expect(after(fit, fewest(fit))).toBe(970);
  expect(isTried(fit, new Set([0, 1, 2]))).toBe(true);
  expect(isTried(fit, new Set([0, 2]))).toBe(false);
  const never = { ...fit, enough: null };
  expect(fewest(never).size).toBe(3);
  expect(isTried(never, fewest(never))).toBe(false);
});

test("later changes are added to what was counted", () => {
  expect(roomNow(room(620), countedIn(fit, room(600), 0))[0].used).toBe(1120);
});

test("never says that it needs nothing more", () => {
  expect(tooMuch(fit)).toBe("10%");
  expect(tooMuch({ ...fit, corners: 1001 })).toBe("1%");
});

test("says what it is doing", () => {
  expect(doingText({ step: "props", done: 3, of: 72 })).toBe("Making props: 3 of 72");
  expect(doingText({ step: "count", tries: null })).not.toBe(doingText({ step: "count", tries: 0 }));
});
