import { expect, test } from "vitest";
import { DEFAULT_SIZES, readSizes } from "./panels";

test("missing or broken saved sizes fall back to the defaults", () => {
  for (const bad of [null, "", "{", "null", "7", '{"right":"wide"}']) expect(readSizes(bad)).toEqual(DEFAULT_SIZES);
});

test("saved sizes are kept inside sensible limits", () => {
  expect(readSizes('{"shelf":148}').shelf).toBe(DEFAULT_SIZES.shelf);
  expect(readSizes('{"right":400,"shelf":99999,"outliner":-5}')).toEqual({ right: 400, shelf: 420, outliner: 90, groups: 440, board: 380, code: 560 });
});
