import "@testing-library/jest-dom/vitest";

import { cleanup, configure } from "@testing-library/react";
import { afterAll, afterEach, beforeEach, expect } from "vitest";

import { openSessionGate } from "@/lib/session-gate";

import { installMatchMedia, setCoarsePointer, setViewportWidth } from "./match-media";
import { server } from "./msw/server";

const DEFAULT_VIEWPORT_WIDTH = 1280;

class ResizeObserverStub {
  observe(): void {}
  unobserve(): void {}
  disconnect(): void {}
}

globalThis.ResizeObserver = ResizeObserverStub;
Element.prototype.scrollIntoView = () => undefined;
Element.prototype.hasPointerCapture = () => false;
Element.prototype.setPointerCapture = () => undefined;
Element.prototype.releasePointerCapture = () => undefined;
document.elementFromPoint = () => null;

configure({ asyncUtilTimeout: 5_000 });
installMatchMedia();
server.listen({ onUnhandledFrame: "error" });

const interceptedFetch = globalThis.fetch;
globalThis.fetch = (input, init) =>
  interceptedFetch(input, init).catch((error: unknown) => {
    const cause = error instanceof Error ? (error.cause as { name?: string; code?: string; message?: string; stack?: string } | undefined) : undefined;
    const aborted = typeof error === "object" && error !== null && (error as { name?: string }).name === "AbortError";
    if (!aborted && !(cause instanceof Response)) {
      const { currentTestName, testPath } = expect.getState();
      process.stderr.write(
        `DIAG ${JSON.stringify({ url: input instanceof Request ? input.url : String(input), test: currentTestName, file: testPath?.split("/").pop(), error: String(error), cause: cause && { name: cause.name, code: cause.code, message: cause.message, stack: cause.stack?.split("\n").slice(0, 9) } })}\n`,
      );
    }
    throw error;
  });

beforeEach(() => {
  setViewportWidth(DEFAULT_VIEWPORT_WIDTH);
  setCoarsePointer(false);
});

afterEach(() => {
  cleanup();
  server.resetHandlers();
  window.localStorage.clear();
  window.sessionStorage.clear();
  openSessionGate();
  document.cookie = "sidebar_state=; max-age=0; path=/";
});

afterAll(() => {
  globalThis.fetch = interceptedFetch;
  server.close();
});
