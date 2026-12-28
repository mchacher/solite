import preact from "@preact/preset-vite";
import { fileURLToPath } from "node:url";
import { defineConfig } from "vitest/config";
import { i18nAlias } from "./vite.config.ts";

export default defineConfig({
  plugins: [preact()],
  resolve: {
    alias: {
      ...i18nAlias,
      // dnd-kit (inlined below) imports `react` and `react-dom`: they are preact/compat here as in the build.
      // Node would take dnd-kit's CommonJS build, which requires the real `react`: the ES module
      // builds go through Vite.
      ...Object.fromEntries(
        [
          ["@dnd-kit/core", "core/dist/core.esm.js"],
          ["@dnd-kit/sortable", "sortable/dist/sortable.esm.js"],
          ["@dnd-kit/utilities", "utilities/dist/utilities.esm.js"],
          ["@dnd-kit/accessibility", "accessibility/dist/accessibility.esm.js"],
        ].map(([name, file]) => [
          name,
          fileURLToPath(new URL(`./node_modules/@dnd-kit/${file}`, import.meta.url)),
        ]),
      ),
      react: "preact/compat",
      "react-dom": "preact/compat",
      // Node would take lucide's CommonJS build, which requires the real `react`: its ES module
      // build goes through Vite and gets aliased to preact/compat.
      "lucide-react": fileURLToPath(
        new URL("./node_modules/lucide-react/dist/esm/lucide-react.mjs", import.meta.url),
      ),
    },
  },
  // binding-plans.test.ts reads the examples it shares with the core, outside `ui/` (spec 123).
  server: { fs: { allow: [fileURLToPath(new URL("..", import.meta.url))] } },
  test: {
    environment: "jsdom",
    include: ["src/**/*.test.{ts,tsx}"],
    setupFiles: ["src/test-setup.ts"],
    // zustand, lucide-react and dnd-kit import `react`: handled by Vite, not left to Node, it is aliased to preact/compat.
    server: { deps: { inline: ["zustand", "lucide-react", /@dnd-kit/] } },
  },
});
