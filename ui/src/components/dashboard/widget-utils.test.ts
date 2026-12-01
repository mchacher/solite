// The ventilation's places in the dashboard (spec 094): the phone's sheet, the types a tile can
// be added for, its default icon.
import { describe, expect, it } from "vitest";
import { Fan } from "lucide-react";
import { needsDetailSheet } from "./widget-utils";
import { DASHBOARD_EQUIPMENT_TYPES } from "./widget-zone";
import { getWidgetIcon } from "./widget-icons";

describe("the ventilation on the dashboard", () => {
  it("opens the phone's detail sheet, its speed selector being more than a toggle", () => {
    expect(needsDetailSheet("vmc")).toBe(true);
    expect(needsDetailSheet("switch")).toBe(false);
  });

  it("is one of the twenty-one types a tile can be added for, and its icon is the fan", () => {
    expect(DASHBOARD_EQUIPMENT_TYPES).toHaveLength(21);
    expect(DASHBOARD_EQUIPMENT_TYPES).toContain("vmc");
    expect(getWidgetIcon(undefined, "vmc")).toBe(Fan);
  });
});
