import { act, fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { watchPointer } from "./after-pointer-release";
import { showAboveBar } from "./show-above-bar";

const scrollIntoView = vi.fn();

function place(element: Element, top: number, bottom: number) {
  element.getBoundingClientRect = () => new DOMRect(0, top, 300, bottom - top);
}

beforeEach(() => {
  scrollIntoView.mockReset();
  Element.prototype.scrollIntoView = scrollIntoView;
  watchPointer();
  render(
    <form onFocus={showAboveBar}>
      <input aria-label="Coberto" />
      <input aria-label="Livre" />
      <div data-slot="form-actions">
        <button type="button">Salvar</button>
      </div>
    </form>,
  );
  place(screen.getByLabelText("Coberto"), 627, 671);
  place(screen.getByLabelText("Livre"), 100, 144);
  place(screen.getByRole("button").parentElement as HTMLElement, 582, 659);
});

describe("showAboveBar", () => {
  it("brings a field covered by the bar into view", () => {
    act(() => screen.getByLabelText("Coberto").focus());
    expect(scrollIntoView).toHaveBeenCalledExactlyOnceWith({ block: "nearest" });
  });

  it("leaves a field in view and the bar's own buttons where they are", () => {
    act(() => screen.getByLabelText("Livre").focus());
    act(() => screen.getByRole("button").focus());
    expect(scrollIntoView).not.toHaveBeenCalled();
  });

  it("does not move the page under a press", () => {
    fireEvent.pointerDown(screen.getByLabelText("Coberto"));
    act(() => screen.getByLabelText("Coberto").focus());
    fireEvent.pointerUp(screen.getByLabelText("Coberto"));
    expect(scrollIntoView).not.toHaveBeenCalled();
  });
});
