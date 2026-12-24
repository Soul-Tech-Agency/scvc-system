import "@testing-library/jest-dom/vitest";

import { cleanup, configure } from "@testing-library/react";
import { afterAll, afterEach, beforeEach } from "vitest";

import { endSharedSession } from "@/lib/active-company";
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

beforeEach(() => {
  setViewportWidth(DEFAULT_VIEWPORT_WIDTH);
  setCoarsePointer(false);
});

afterEach(() => {
  cleanup();
  server.resetHandlers();
  endSharedSession();
  window.localStorage.clear();
  window.sessionStorage.clear();
  openSessionGate();
  document.cookie = "sidebar_state=; max-age=0; path=/";
});

afterAll(() => {
  server.close();
});
