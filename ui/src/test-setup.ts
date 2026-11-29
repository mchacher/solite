// Runs in every test file (vitest.config.ts, `setupFiles`).
//
// Preact runs a component's effects, and the clean-up of an effect that changed, from a timer (about
// 35 ms after the render). A test file that ends sooner loses its jsdom first, and the late effect
// throws "document is not defined": an unhandled error that fails the whole run, on a slow machine only
// (the CI), whatever the file tests. After the last test of a file, wait for those timers.
import { afterAll, beforeEach } from "vitest";
import { useAuth } from "./store/useAuth";

// Spec 077: the interface hides what Sowel hides from a standard user, so a test that renders a page
// starts as the administrator (a test of a standard user calls `asStandardUser()`).
beforeEach(() => {
  useAuth.setState({
    user: {
      id: "u1",
      username: "admin",
      displayName: "Admin",
      role: "admin",
      preferences: { language: "en" },
      enabled: true,
      lastLoginAt: null,
      createdAt: "2026-11-25T10:00:00.000Z",
    },
  });
});

afterAll(() => new Promise<void>((resolve) => setTimeout(resolve, 80)));
