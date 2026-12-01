// The ventilation's speed selector (spec 094, Sowel's `VmcControl`, unchanged): the buttons, the
// order a click sends, the pill that stays lit until the relays report it.
import { act, cleanup, fireEvent, render, screen } from "@testing-library/preact";
import { afterEach, describe, expect, it, vi } from "vitest";
import { vmc } from "../dashboard/tile-fixtures";
import type { EquipmentWithDetails } from "../../types";
import { VmcControl } from "./VmcControl";

afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

const pressed = (name: string) =>
  screen.getByRole("button", { name }).getAttribute("aria-pressed") === "true";

describe("VmcControl", () => {
  it("offers Off, V1 and V2 with two relays, Off and On with one", () => {
    const { unmount } = render(
      <VmcControl equipment={vmc("v", "V", "z", false, false)} onExecuteOrder={vi.fn()} compact />,
    );
    expect(screen.getAllByRole("button").map((b) => b.textContent)).toEqual(["Off", "V1", "V2"]);
    unmount();
    render(
      <VmcControl
        equipment={vmc("v", "V", "z", false, "absent")}
        onExecuteOrder={vi.fn()}
        compact
      />,
    );
    expect(screen.getAllByRole("button").map((b) => b.textContent)).toEqual(["Off", "On"]);
  });

  it("a click sends one speed order, lights the pill at once and disables the buttons meanwhile", async () => {
    let finish: () => void = () => {};
    const execute = vi.fn(
      () =>
        new Promise<void>((resolve) => {
          finish = resolve;
        }),
    );
    render(<VmcControl equipment={vmc("v", "V", "z", false, false)} onExecuteOrder={execute} />);
    fireEvent.click(screen.getByRole("button", { name: "V2" }));
    expect(execute).toHaveBeenCalledTimes(1);
    expect(execute).toHaveBeenCalledWith("speed", "v2");
    expect(pressed("Off")).toBe(false);
    // The spinner replaces the label of the clicked button; every button is disabled.
    const all = screen.getAllByRole("button") as HTMLButtonElement[];
    expect(all.every((b) => b.disabled)).toBe(true);
    expect(all[2].getAttribute("aria-pressed")).toBe("true");
    await act(async () => finish());
    expect((screen.getAllByRole("button") as HTMLButtonElement[]).some((b) => b.disabled)).toBe(
      false,
    );
  });

  it("keeps the pill lit until the observed speed catches up, so V1 to V2 shows no transient Off", async () => {
    const execute = vi.fn(async () => {});
    const { rerender } = render(
      <VmcControl equipment={vmc("v", "V", "z", true, false)} onExecuteOrder={execute} compact />,
    );
    expect(pressed("V1")).toBe(true);
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "V2" }));
    });
    const show = (eq: EquipmentWithDetails) =>
      rerender(<VmcControl equipment={eq} onExecuteOrder={execute} compact />);
    // The relays go through Off for a moment: V2 stays lit, Off never does.
    show(vmc("v", "V", "z", false, false));
    expect(pressed("V2")).toBe(true);
    expect(pressed("Off")).toBe(false);
    show(vmc("v", "V", "z", false, true));
    expect(pressed("V2")).toBe(true);
  });

  it("releases the pill after 6 s when the relays never report it", async () => {
    vi.useFakeTimers();
    const execute = vi.fn(async () => {});
    render(
      <VmcControl equipment={vmc("v", "V", "z", false, false)} onExecuteOrder={execute} compact />,
    );
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "V1" }));
    });
    expect(pressed("V1")).toBe(true);
    await act(async () => {
      vi.advanceTimersByTime(6_100);
    });
    expect(pressed("V1")).toBe(false);
    expect(pressed("Off")).toBe(true);
  });
});
