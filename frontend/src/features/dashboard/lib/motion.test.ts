import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { glide, settle } from "./motion";

const media = (matches: boolean) =>
  vi.spyOn(window, "matchMedia").mockReturnValue({ matches } as MediaQueryList);

function card(translate = "", transform = "none") {
  const element = document.createElement("div");
  element.style.translate = translate;
  element.style.transform = transform;
  const running: { cancel: ReturnType<typeof vi.fn> }[] = [];
  const animate = vi.fn(() => {
    running.push({ cancel: vi.fn() });
    return running.at(-1);
  });
  element.animate = animate as unknown as typeof element.animate;
  return { element, animate, running };
}

beforeEach(() => {
  vi.stubGlobal(
    "DOMMatrix",
    class {
      m41: number;
      m42: number;
      constructor(transform: string) {
        [this.m41, this.m42] = [...(transform.match(/-?\d+/g) ?? []), 0, 0].map(Number);
      }
    },
  );
});
afterEach(() => vi.restoreAllMocks());

describe("motion", () => {
  it("goes on from where the card is when it changes direction, with one animation at a time", () => {
    media(false);
    const { element, animate, running } = card();
    document.body.append(element);
    glide([[element, 10, 0]]);
    element.style.transform = "translate(6px, 0px)";
    glide([[element, -20, 5]]);
    expect(animate).toHaveBeenNthCalledWith(
      1,
      [{ transform: "translate(10px, 0px)" }, { transform: "translate(0px, 0px)" }],
      expect.objectContaining({ duration: 200 }),
    );
    expect(animate).toHaveBeenLastCalledWith(
      [{ transform: "translate(-14px, 5px)" }, { transform: "translate(0px, 0px)" }],
      expect.anything(),
    );
    expect(running.map(({ cancel }) => cancel.mock.calls.length)).toEqual([1, 0]);
  });

  it("settles a dropped card from where the pointer left it", () => {
    media(false);
    const { element, animate } = card("30px 12px");
    settle(element);
    expect(animate).toHaveBeenNthCalledWith(1, [{ transform: "translate(30px, 12px)" }, expect.anything()], expect.anything());
  });

  it("animates nothing with reduced motion", () => {
    media(true);
    const { element, animate } = card("30px 12px");
    glide([[element, 10, 0]]);
    settle(element);
    expect(animate).not.toHaveBeenCalled();
  });
});
