import { describe, expect, it, vi } from "vitest";

import { afterPointerRelease, watchPointer } from "./after-pointer-release";

describe("afterPointerRelease", () => {
  it("runs at once when no pointer is pressed", () => {
    const callback = vi.fn();

    afterPointerRelease(callback);

    expect(callback).toHaveBeenCalledTimes(1);
  });

  it("waits for the pointer to be released and for the click that follows", async () => {
    watchPointer();
    const callback = vi.fn();
    window.dispatchEvent(new Event("pointerdown"));

    afterPointerRelease(callback);
    expect(callback).not.toHaveBeenCalled();
    window.dispatchEvent(new Event("pointerup"));
    expect(callback).not.toHaveBeenCalled();

    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(callback).toHaveBeenCalledTimes(1);
  });
});
