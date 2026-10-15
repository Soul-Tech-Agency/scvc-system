import { act, renderHook } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";

import { useSearchParam } from "./use-search-param";

describe("useSearchParam", () => {
  afterEach(() => window.history.pushState({}, "", "/"));

  it("reads a parameter of the address without suspending, and follows the back button", () => {
    window.history.pushState({}, "", "/entrar?retorno=%2Fparceiros&motivo=sessao");
    const { result } = renderHook(() => useSearchParam("retorno"));
    expect(result.current).toBe("/parceiros");

    act(() => {
      window.history.pushState({}, "", "/entrar");
      window.dispatchEvent(new PopStateEvent("popstate"));
    });

    expect(result.current).toBeNull();
  });
});
