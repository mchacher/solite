// The ventilation's speed as the interface reads it (spec 094, Sowel's `vmcSpeedOf`, unchanged).
import { describe, expect, it } from "vitest";
import { dataBinding } from "../../test-utils";
import { vmc } from "../dashboard/tile-fixtures";
import { vmcSpeedOf } from "./vmcSpeed";

describe("vmcSpeedOf", () => {
  it("reads V2 when high is on, V1 when only low is on, off otherwise", () => {
    expect(vmcSpeedOf(vmc("v", "V", "z", true, false))).toBe("v1");
    expect(vmcSpeedOf(vmc("v", "V", "z", false, true))).toBe("v2");
    expect(vmcSpeedOf(vmc("v", "V", "z", false, false))).toBe("off");
  });

  it("reads V2 when both relays are observed on: nothing is commanded", () => {
    expect(vmcSpeedOf(vmc("v", "V", "z", true, true))).toBe("v2");
  });

  it("a state binding with a null value reads off, even beside a computed speed", () => {
    const eq = vmc("v", "V", "z", null, "absent", {
      dataBindings: [dataBinding("low", "on_off_state", null, { equipmentId: "v" })],
      computedData: [{ alias: "speed", value: "v2", lastUpdated: null }],
    });
    expect(vmcSpeedOf(eq)).toBe("off");
  });

  it("with no low or high state binding reads the computed speed, else unknown", () => {
    const withComputed = vmc("v", "V", "z", null, "absent", {
      computedData: [{ alias: "speed", value: "v1", lastUpdated: null }],
    });
    expect(vmcSpeedOf(withComputed)).toBe("v1");
    expect(vmcSpeedOf(vmc("v", "V", "z", null, "absent"))).toBeNull();
    const junk = vmc("v", "V", "z", null, "absent", {
      computedData: [{ alias: "speed", value: "fast", lastUpdated: null }],
    });
    expect(vmcSpeedOf(junk)).toBeNull();
  });
});
