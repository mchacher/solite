import { describe, it, expect } from "vitest";
import { DoorClosed, DoorOpen, HelpCircle } from "lucide-react";
import type { ReactElement } from "react";
import i18n from "../../i18n";
import {
  formatBooleanSensor,
  getSensorCategoryIcon,
  getSensorIcon,
  isBooleanActive,
  isBooleanKnown,
} from "./sensorUtils";
import { EMPTY } from "../../lib/format";
import { dataBinding } from "../../test-utils";

const t = i18n.getFixedT("en");
const CATEGORIES = ["smoke", "water_leak", "contact_door", "contact_window", "motion"] as const;
const iconOf = (node: unknown) => (node as ReactElement).type;

describe("formatBooleanSensor", () => {
  it.each(CATEGORIES)("never says a %s without a reading is at rest", (category) => {
    for (const v of [null, undefined, "", "unavailable"]) {
      expect(isBooleanKnown(category, v), String(v)).toBe(false);
      expect(isBooleanActive(category, v), String(v)).toBe(false);
      expect(formatBooleanSensor(category, v, t), String(v)).toBe(EMPTY);
      expect(formatBooleanSensor(category, v), String(v)).toBe(EMPTY);
    }
    for (const v of [true, false, "ON", "off", 0, 1]) {
      expect(isBooleanKnown(category, v), String(v)).toBe(true);
      expect(formatBooleanSensor(category, v, t), String(v)).not.toBe(EMPTY);
    }
  });

  it.each([
    ["smoke", false, true],
    ["water_leak", false, true],
    ["motion", false, true],
    ["contact_door", true, false],
    ["contact_window", true, false],
  ] as const)("words a %s at rest and active", (category, rest, active) => {
    const words = {
      smoke: ["OK", "Alert!"],
      water_leak: ["OK", "Leak!"],
      motion: ["Clear", "Detected"],
      contact_door: ["Closed", "Open"],
      contact_window: ["Closed", "Open"],
    }[category];
    expect([formatBooleanSensor(category, rest), formatBooleanSensor(category, active)]).toEqual(
      words,
    );
  });
});

describe("getSensorCategoryIcon", () => {
  it.each([
    [false, DoorOpen],
    ["OPEN", DoorOpen],
    [true, DoorClosed],
    ["CLOSED", DoorClosed],
    [null, HelpCircle],
    ["unavailable", HelpCircle],
  ])("draws a contact at %s as its word says", (value, icon) => {
    for (const category of ["contact_door", "contact_window"] as const) {
      expect(iconOf(getSensorCategoryIcon(category, value))).toBe(icon);
      expect(iconOf(getSensorIcon([dataBinding("c", category, value)]))).toBe(icon);
    }
  });
});
