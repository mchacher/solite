import { cleanup, render, screen, waitFor } from "@testing-library/preact";
import { afterEach, describe, expect, it, vi } from "vitest";
import { asStandardUser, resetStores } from "../../test-utils";
import { useAuth } from "../../store/useAuth";
import { AdminRoute } from "./AdminRoute";

afterEach(() => {
  cleanup();
  resetStores();
  vi.unstubAllGlobals();
  window.location.hash = "";
});

describe("AdminRoute (spec 077, R6)", () => {
  it("shows its page to an administrator", () => {
    window.location.hash = "#/users";
    render(
      <AdminRoute>
        <p>Admin page</p>
      </AdminRoute>,
    );
    expect(screen.getByText("Admin page")).toBeTruthy();
    expect(window.location.hash).toBe("#/users");
  });

  it("sends a standard user to the dashboard and shows nothing", async () => {
    window.location.hash = "#/users";
    asStandardUser();
    render(
      <AdminRoute>
        <p>Admin page</p>
      </AdminRoute>,
    );
    expect(screen.queryByText("Admin page")).toBeNull();
    await waitFor(() => expect(window.location.hash).toBe("#/dashboard"));
  });

  it("shows nothing and does not redirect while the user is not known yet", () => {
    window.location.hash = "#/users";
    useAuth.setState({ user: null });
    render(
      <AdminRoute>
        <p>Admin page</p>
      </AdminRoute>,
    );
    expect(screen.queryByText("Admin page")).toBeNull();
    expect(window.location.hash).toBe("#/users");
  });
});
