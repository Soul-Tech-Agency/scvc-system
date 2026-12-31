import { onTestFinished, vi } from "vitest";

export function fakeNavigation() {
  const navigation = Object.assign(new EventTarget(), {
    traverseTo: vi.fn(() => ({ committed: Promise.resolve(), finished: Promise.resolve() })),
  });
  vi.stubGlobal("navigation", navigation);
  onTestFinished(() => void vi.unstubAllGlobals());
  return {
    traverseTo: navigation.traverseTo,
    back: (key = "previous", { cancelable = true, userInitiated = true, path = "/anterior" } = {}): Event => {
      const event = Object.assign(new Event("navigate", { cancelable }), {
        navigationType: "traverse",
        userInitiated,
        destination: { key, url: new URL(path, location.href).href },
      });
      navigation.dispatchEvent(event);
      return event;
    },
  };
}
