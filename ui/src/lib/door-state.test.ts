import { describe, expect, it } from "vitest";
import { doorState, isDoorOpenForCount } from "./door-state";

const word = (value: unknown) => ({ alias: "state", category: "generic", value });
const position = (value: unknown) => ({ alias: "position", category: "shutter_position", value });

describe("Sowel's door state (spec 190), as the box reads it", () => {
  it("reads the word, trimmed and in any case", () => {
    expect(doorState([word("OPEN")])).toBe("open");
    expect(doorState([word("closed")])).toBe("closed");
    expect(doorState([word(" Opening ")])).toBe("moving");
    expect(doorState([word("CLOSING")])).toBe("moving");
    expect(doorState([word("FAULT")])).toBe("fault");
  });

  it("ignores a word it does not know and a numeric state, and falls back to the position", () => {
    expect(doorState([word("AJAR"), position(40)])).toBe("open");
    expect(doorState([word(3), position(0)])).toBe("closed");
    expect(doorState([word("AJAR")])).toBe("unknown");
    expect(doorState([])).toBe("unknown");
  });

  it("counts open anything not proven closed", () => {
    expect(["open", "moving", "fault"].map((s) => isDoorOpenForCount(s as never))).toEqual([
      true,
      true,
      true,
    ]);
    expect(isDoorOpenForCount("closed")).toBe(false);
    expect(isDoorOpenForCount("unknown")).toBe(false);
  });
});
