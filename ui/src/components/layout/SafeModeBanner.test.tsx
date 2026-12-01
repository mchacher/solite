import { act, cleanup, render, screen } from "@testing-library/preact";
import { afterEach, describe, expect, it } from "vitest";
import { setLanguage } from "../../i18n";
import { resetStores } from "../../test-utils";
import { useSupervisor } from "../../store/useSupervisor";
import { SafeModeBanner } from "./SafeModeBanner";

afterEach(() => {
  cleanup();
  resetStores();
});

const status = (mode: string) => ({
  mode: mode as "safe",
  bootCause: "panic",
  lastIncident: "panic",
  restartsLastHour: 3,
  restartsLastDay: 3,
});

describe("SafeModeBanner", () => {
  it("says what happened and what still works in safe mode", () => {
    useSupervisor.setState({ status: status("safe") });
    render(<SafeModeBanner />);
    const line = screen.getByRole("status");
    expect(line.textContent).toContain("Safe mode");
    expect(line.textContent).toContain("automations are stopped");
    expect(line.textContent).toContain("updates still work");
    expect(line.textContent).toContain("tries again by itself");
    expect(line.textContent).not.toContain("home is not loaded");
  });

  it("adds that the home is not loaded in the bare safe mode", () => {
    useSupervisor.setState({ status: status("safe-bare") });
    render(<SafeModeBanner />);
    const line = screen.getByRole("status");
    expect(line.textContent).toContain("automations are stopped");
    expect(line.textContent).toContain("home is not loaded");
  });

  it("shows nothing in normal mode", () => {
    useSupervisor.setState({ status: status("normal") });
    render(<SafeModeBanner />);
    expect(screen.queryByRole("status")).toBeNull();
  });

  it("shows nothing while the status is not read", () => {
    render(<SafeModeBanner />);
    expect(screen.queryByRole("status")).toBeNull();
  });

  it("gives an administrator a Health link to the Resources page", () => {
    useSupervisor.setState({ status: status("safe") });
    render(<SafeModeBanner />);
    expect(screen.getByRole("link", { name: "Health" }).getAttribute("href")).toBe("#/resources");
  });

  it("is written in French when the language is French", () => {
    useSupervisor.setState({ status: status("safe") });
    act(() => setLanguage("fr"));
    render(<SafeModeBanner />);
    expect(screen.getByRole("status").textContent).toContain("Mode sûr");
  });

  it("treats a mode it does not know as safe mode", () => {
    useSupervisor.setState({ status: status("something-new") });
    render(<SafeModeBanner />);
    expect(screen.getByRole("status").textContent).toContain("automations are stopped");
  });
});
