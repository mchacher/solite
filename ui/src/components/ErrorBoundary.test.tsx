import { cleanup, fireEvent, render, screen } from "@testing-library/preact";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { ErrorBoundary } from "./ErrorBoundary";

function Boom({ fail }: { fail: boolean }) {
  if (fail) throw new Error("kaboom");
  return <p>page ok</p>;
}

beforeEach(() => {
  // The boundary logs what it catches: keep the test output clean.
  vi.spyOn(console, "error").mockImplementation(() => {});
});
afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

describe("ErrorBoundary", () => {
  it("renders its children when nothing fails", () => {
    render(
      <ErrorBoundary>
        <Boom fail={false} />
      </ErrorBoundary>,
    );
    expect(screen.getByText("page ok")).toBeTruthy();
  });

  it("shows the error instead of a blank page, and Dismiss draws the children again", () => {
    let fail = true;
    const Page = () => <Boom fail={fail} />;
    render(
      <ErrorBoundary>
        <Page />
      </ErrorBoundary>,
    );
    expect(screen.getByText("kaboom")).toBeTruthy();
    expect(screen.getByRole("heading").textContent).toBe("Something went wrong");
    fail = false;
    fireEvent.click(screen.getByRole("button", { name: "Dismiss" }));
    expect(screen.getByText("page ok")).toBeTruthy();
  });

  it("clears the error when the reset key changes (going to another page)", () => {
    const { rerender } = render(
      <ErrorBoundary resetKey="#/a">
        <Boom fail={true} />
      </ErrorBoundary>,
    );
    expect(screen.getByText("kaboom")).toBeTruthy();
    rerender(
      <ErrorBoundary resetKey="#/b">
        <Boom fail={false} />
      </ErrorBoundary>,
    );
    expect(screen.getByText("page ok")).toBeTruthy();
  });
});
