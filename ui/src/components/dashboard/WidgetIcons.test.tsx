import { cleanup, render } from "@testing-library/preact";
import { afterEach, describe, expect, it } from "vitest";
import {
  AwningWidgetIcon,
  EnergyMeterIcon,
  GarageDoorIcon,
  GateWidgetIcon,
  PoolCoverIcon,
  PoolPumpIcon,
  SlidingGateIcon,
} from "./WidgetIcons";

afterEach(cleanup);

describe("the drawings brought back from Sowel's file (spec 091)", () => {
  it("render, in each of their states, without error", () => {
    const drawings = [
      <AwningWidgetIcon deployed />,
      <AwningWidgetIcon deployed={false} />,
      <GateWidgetIcon open />,
      <GateWidgetIcon open={false} />,
      <SlidingGateIcon open />,
      <SlidingGateIcon open={false} />,
      <GarageDoorIcon open />,
      <GarageDoorIcon open={false} />,
      <PoolPumpIcon on />,
      <PoolPumpIcon on={false} />,
      <PoolCoverIcon position={0} />,
      <PoolCoverIcon position={50} />,
      <PoolCoverIcon position={null} />,
      <EnergyMeterIcon />,
    ];
    for (const drawing of drawings) {
      const { container, unmount } = render(drawing);
      expect(container.querySelector("svg")).not.toBeNull();
      unmount();
    }
  });

  it("draw an open gate differently from a closed one", () => {
    const html = (open: boolean) => {
      const { container, unmount } = render(<GateWidgetIcon open={open} />);
      const out = container.innerHTML.replace(/id="[^"]*"|url\(#[^)]*\)/g, "");
      unmount();
      return out;
    };
    expect(html(true)).not.toEqual(html(false));
  });
});
