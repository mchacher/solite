import { afterEach, describe, expect, it, vi } from "vitest";
import { mockApi, resetStores } from "../test-utils";
import { useEquipments } from "./useEquipments";
import { vmc } from "../components/dashboard/tile-fixtures";
import { vmcSpeedOf } from "../components/equipments/vmcSpeed";

afterEach(() => {
  resetStores();
  vi.unstubAllGlobals();
});

const EQ = "/api/v1/equipments";

describe("useEquipments binding actions (spec 030, R3, R4)", () => {
  it("removeDataBinding deletes the binding, then reads the list again", async () => {
    const api = mockApi({
      [`DELETE ${EQ}/e/data-bindings/b1`]: { status: 204 },
      [`GET ${EQ}`]: { body: [] },
    });
    await useEquipments.getState().removeDataBinding("e", "b1");
    expect(api.calls.map((c) => c.key)).toEqual([`DELETE ${EQ}/e/data-bindings/b1`, `GET ${EQ}`]);
  });

  it("removeOrderBinding deletes the binding, then reads the list again", async () => {
    const api = mockApi({
      [`DELETE ${EQ}/e/order-bindings/b2`]: { status: 204 },
      [`GET ${EQ}`]: { body: [] },
    });
    await useEquipments.getState().removeOrderBinding("e", "b2");
    expect(api.calls.map((c) => c.key)).toEqual([`DELETE ${EQ}/e/order-bindings/b2`, `GET ${EQ}`]);
  });

  it("addOrderBinding posts {deviceOrderId, alias}, then reads the list again", async () => {
    const api = mockApi({
      [`POST ${EQ}/e/order-bindings`]: { status: 201, body: {} },
      [`GET ${EQ}`]: { body: [] },
    });
    await useEquipments.getState().addOrderBinding("e", "do-1", "state");
    expect(api.calls).toEqual([
      { key: `POST ${EQ}/e/order-bindings`, body: { deviceOrderId: "do-1", alias: "state" } },
      { key: `GET ${EQ}`, body: undefined },
    ]);
  });

  it("addDataBinding posts {deviceDataId, alias}, and a refusal is thrown with no read", async () => {
    const api = mockApi({
      [`POST ${EQ}/e/data-bindings`]: [
        { status: 201, body: {} },
        { status: 400, body: { error: "Too many data bindings" } },
      ],
      [`GET ${EQ}`]: { body: [] },
    });
    await useEquipments.getState().addDataBinding("e", "dd-1", "state");
    await expect(useEquipments.getState().addDataBinding("e", "dd-2", "x")).rejects.toThrow(
      "Too many data bindings",
    );
    expect(api.count(`GET ${EQ}`)).toBe(1);
  });

  it("updateEquipment sends enabled", async () => {
    const api = mockApi({ [`PUT ${EQ}/e`]: { body: {} }, [`GET ${EQ}`]: { body: [] } });
    await useEquipments.getState().updateEquipment("e", { enabled: false });
    expect(api.calls[0]).toEqual({ key: `PUT ${EQ}/e`, body: { enabled: false } });
  });

  it("is loaded once the equipments were read, and not before", async () => {
    mockApi({ [`GET ${EQ}`]: { body: [] } });
    expect(useEquipments.getState().loaded).toBe(false);
    await useEquipments.getState().fetchEquipments();
    expect(useEquipments.getState().loaded).toBe(true);
  });
});

describe("a ventilation's events (spec 094)", () => {
  it("a speed event with no speed binding becomes computed data, a low event updates its binding", () => {
    const eq = vmc("vm", "Ventilation", "z", false, "absent");
    useEquipments.setState({ equipments: [eq], loaded: true });
    useEquipments.getState().handleEquipmentDataChanged("vm", "speed", "v1");
    expect(useEquipments.getState().equipments[0].computedData?.[0]).toMatchObject({
      alias: "speed",
      value: "v1",
    });
    expect(vmcSpeedOf(useEquipments.getState().equipments[0])).toBe("off");
    useEquipments.getState().handleEquipmentDataChanged("vm", "low", true);
    const after = useEquipments.getState().equipments[0];
    expect(after.dataBindings.find((b) => b.alias === "low")?.value).toBe(true);
    expect(vmcSpeedOf(after)).toBe("v1");
  });

  it("with no state binding at all the computed speed is what the control reads", () => {
    const eq = vmc("vm", "Ventilation", "z", null, "absent");
    useEquipments.setState({ equipments: [eq], loaded: true });
    useEquipments.getState().handleEquipmentDataChanged("vm", "speed", "v2");
    expect(vmcSpeedOf(useEquipments.getState().equipments[0])).toBe("v2");
  });
});
