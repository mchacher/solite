import { cleanup, render, screen } from "@testing-library/preact";
import { afterEach, describe, expect, it } from "vitest";
import { resetStores } from "../../test-utils";
import { useClock } from "../../store/useClock";
import { ClockBanner } from "./ClockBanner";

afterEach(() => {
  cleanup();
  resetStores();
});

describe("ClockBanner", () => {
  it("shows only while the dongle waits for the time", () => {
    const { container, rerender } = render(<ClockBanner />);
    expect(container.textContent).toBe("");
    useClock.setState({ waiting: true });
    rerender(<ClockBanner />);
    expect(screen.getByRole("status").textContent).toBe(
      "The dongle does not know the time yet: schedules wait for it.",
    );
  });
});
