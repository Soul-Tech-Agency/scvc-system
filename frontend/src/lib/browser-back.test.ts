import { describe, expect, it } from "vitest";

import { fakeNavigation } from "@/test/browser-navigation";

import { leaveTo } from "./browser-back";

describe("leaveTo", () => {
  it("leaves without the browser's own question, which comes back if the page stays", async () => {
    const navigation = fakeNavigation();
    const warn = (event: Event) => event.preventDefault();
    window.addEventListener("beforeunload", warn);
    const asks = () => !window.dispatchEvent(new Event("beforeunload", { cancelable: true }));
    expect(asks()).toBe(true);
    leaveTo("before");
    expect(asks()).toBe(false);
    expect(navigation.traverseTo).toHaveBeenCalledExactlyOnceWith("before");
    await expect.poll(asks).toBe(true);
    window.removeEventListener("beforeunload", warn);
  });
});
