import { act, cleanup, render, screen } from "@testing-library/react";
import { afterAll, beforeEach, expect, it, vi } from "vitest";

import { useWidth } from "./use-overflow";

const RealObserver = globalThis.ResizeObserver;
const observed = new Set<Element>();
const created: ResizeObserverCallback[] = [];
let width = 300;

beforeEach(() => {
  globalThis.ResizeObserver = class {
    constructor(callback: ResizeObserverCallback) {
      created.push(callback);
    }
    observe(element: Element) {
      observed.add(element);
    }
    unobserve(element: Element) {
      observed.delete(element);
    }
    disconnect() {}
  };
  vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockImplementation(() => width);
});

afterAll(() => {
  vi.restoreAllMocks();
  globalThis.ResizeObserver = RealObserver;
});

function Number({ id }: { id: string }) {
  const { ref, width: measured } = useWidth<HTMLParagraphElement>();
  return (
    <p ref={ref} data-testid={id}>
      {measured}
    </p>
  );
}

const resize = (elements: Element[]) =>
  act(() => created[0](elements.map((target) => ({ target }) as unknown as ResizeObserverEntry), {} as ResizeObserver));

it("measures every number with one observer, and before the callback returns", () => {
  render(
    <>
      <Number id="one" />
      <Number id="two" />
      <Number id="three" />
    </>,
  );
  const [one, two, three] = ["one", "two", "three"].map((id) => screen.getByTestId(id));
  expect(created).toHaveLength(1);
  expect([...observed]).toEqual([one, two, three]);

  width = 180;
  resize([one, two]);
  expect([one, two, three].map((element) => element.textContent)).toEqual(["180", "180", "300"]);

  cleanup();
  expect(observed.size).toBe(0);
  expect(() => resize([one])).not.toThrow();
  render(<Number id="four" />);
  expect(created).toHaveLength(1);
  expect(screen.getByTestId("four")).toHaveTextContent("180");
});
