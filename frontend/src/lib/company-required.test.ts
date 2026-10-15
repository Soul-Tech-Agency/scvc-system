import { act, renderHook } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";

import {
  isCompanyChoiceRequested,
  requestCompanyChoice,
  settleCompanyChoice,
  useCompanyChoiceRequested,
} from "./company-required";

describe("the request to choose a company", () => {
  afterEach(() => settleCompanyChoice());

  it("opens once and closes when settled", () => {
    const { result } = renderHook(() => useCompanyChoiceRequested());
    expect(result.current).toBe(false);

    act(() => {
      requestCompanyChoice();
      requestCompanyChoice();
    });
    expect(result.current).toBe(true);
    expect(isCompanyChoiceRequested()).toBe(true);

    act(() => settleCompanyChoice());
    expect(result.current).toBe(false);
  });
});
