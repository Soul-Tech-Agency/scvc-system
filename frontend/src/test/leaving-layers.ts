import userEvent from "@testing-library/user-event";
import { expect, vi } from "vitest";

export function neverFinishLeaving() {
  const computedStyle = window.getComputedStyle.bind(window);
  vi.spyOn(window, "getComputedStyle").mockImplementation((element, pseudo) => {
    const leaves = () =>
      element.getAttribute("data-state") === "closed" && element.classList.contains("data-closed:animate-out");
    return new Proxy(computedStyle(element, pseudo), {
      get(style, property) {
        if (property === "animationName") return leaves() ? "exit" : "none";
        const value: unknown = Reflect.get(style, property, style);
        return typeof value === "function" ? value.bind(style) : value;
      },
    });
  });
}

export async function giveUpAndPress(target: HTMLElement, key: string) {
  expect(target).toHaveFocus();
  await userEvent.keyboard("{Escape}");
  expect(target).toHaveFocus();
  await userEvent.keyboard(key);
}
