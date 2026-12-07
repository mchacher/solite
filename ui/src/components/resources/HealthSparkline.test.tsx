import { cleanup, render } from "@testing-library/preact";
import { afterEach, describe, expect, it } from "vitest";
import { HealthSparkline } from "./HealthSparkline";

afterEach(cleanup);

/** The y of each point of the drawn path (`M x,y L x,y ...`). */
function ys(container: Element): number[] {
  const d = container.querySelector("path")!.getAttribute("d")!;
  return [...d.matchAll(/(-?[\d.]+),(-?[\d.]+)/g)].map((m) => Number(m[2]));
}

describe("HealthSparkline's scale (spec 113)", () => {
  const draw = (values: (number | null)[], scale?: { min: number; max: number }) =>
    render(
      <HealthSparkline
        values={values}
        tone="success"
        label="line"
        active={null}
        onActive={() => {}}
        scale={scale}
      />,
    ).container;

  it("draws a point at the middle of the scale at mid-height, whatever the other points", () => {
    // Height 32, padding 3: the middle is y 16.
    const a = ys(draw([50, 52], { min: 0, max: 100 }));
    expect(a[0]).toBe(16);
    cleanup();
    const b = ys(draw([50, 99], { min: 0, max: 100 }));
    expect(b[0]).toBe(16);
  });

  it("fits the values and the floor when no scale is given", () => {
    const [first, second] = ys(draw([10, 20]));
    // The lowest point is at the bottom, the highest at the top.
    expect(first).toBe(29);
    expect(second).toBe(3);
  });
});
