import { afterEach, describe, expect, it, vi } from "vitest";

import { glide, settle } from "./motion";

const media = (matches: boolean) =>
  vi.spyOn(window, "matchMedia").mockReturnValue({ matches } as MediaQueryList);

function card(translate = "") {
  const element = document.createElement("div");
  element.style.translate = translate;
  const animate = vi.fn();
  element.animate = animate;
  return { element, animate };
}

afterEach(() => vi.restoreAllMocks());

describe("motion", () => {
  it("adds the glide on top of one still running, so the card never jumps back", () => {
    media(false);
    const { element, animate } = card();
    glide(element, "10px", "0px");
    expect(animate).toHaveBeenCalledWith(
      [{ transform: "translate(10px, 0px)" }, { transform: "translate(0px, 0px)" }],
      expect.objectContaining({ duration: 200, composite: "add" }),
    );
  });

  it("settles a dropped card from where the pointer left it", () => {
    media(false);
    const { element, animate } = card("30px 12px");
    settle(element);
    expect(animate.mock.calls[0][0][0]).toEqual({ transform: "translate(30px, 12px)" });
  });

  it("animates nothing with reduced motion", () => {
    media(true);
    const { element, animate } = card("30px 12px");
    glide(element, "10px", "0px");
    settle(element);
    expect(animate).not.toHaveBeenCalled();
  });
});
