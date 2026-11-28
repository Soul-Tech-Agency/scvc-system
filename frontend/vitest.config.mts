import react from "@vitejs/plugin-react";
import { defineConfig } from "vitest/config";

const isCI = Boolean(process.env.CI) && process.env.CI !== "false";

export default defineConfig({
  plugins: [react()],
  resolve: {
    tsconfigPaths: true,
  },
  test: {
    environment: "jsdom",
    setupFiles: ["./src/test/setup.ts"],
    include: ["src/**/*.test.{ts,tsx}"],
    env: {
      NEXT_PUBLIC_API_URL: "http://api.test",
      TZ: "UTC",
    },
    testTimeout: isCI ? 30_000 : 15_000,
    ...(isCI ? { pool: "forks" as const, maxWorkers: 2, isolate: true } : {}),
    restoreMocks: true,
    unstubGlobals: true,
  },
});
