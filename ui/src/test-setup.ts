// Runs in every test file (vitest.config.ts, `setupFiles`).
//
// Preact runs a component's effects, and the clean-up of an effect that changed, from a timer (about
// 35 ms after the render). A test file that ends sooner loses its jsdom first, and the late effect
// throws "document is not defined": an unhandled error that fails the whole run, on a slow machine only
// (the CI), whatever the file tests. After the last test of a file, wait for those timers.
import { afterAll } from "vitest";

afterAll(() => new Promise<void>((resolve) => setTimeout(resolve, 80)));
