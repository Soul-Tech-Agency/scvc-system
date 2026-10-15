import "@testing-library/jest-dom/vitest";

import { cleanup } from "@testing-library/react";
import { afterAll, afterEach, beforeEach } from "vitest";

import { openSessionGate } from "@/lib/session-gate";

import { installMatchMedia, setViewportWidth } from "./match-media";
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

installMatchMedia();
server.listen({ onUnhandledFrame: "error" });

beforeEach(() => {
  setViewportWidth(DEFAULT_VIEWPORT_WIDTH);
});

afterEach(() => {
  cleanup();
  server.resetHandlers();
  window.localStorage.clear();
  openSessionGate();
  document.cookie = "sidebar_state=; max-age=0; path=/";
});

afterAll(() => {
  server.close();
});
