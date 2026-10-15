import { act, renderHook } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";

import {
  ACTIVE_COMPANY_KEY,
  clearActiveCompanyId,
  getActiveCompanyId,
  setActiveCompanyId,
  subscribeActiveCompany,
  useActiveCompanyId,
} from "./active-company";

describe("active company", () => {
  it("is null when none was chosen", () => {
    expect(getActiveCompanyId()).toBeNull();
  });

  it("is kept in localStorage under active_company_id", () => {
    setActiveCompanyId("company-1");

    expect(window.localStorage.getItem(ACTIVE_COMPANY_KEY)).toBe("company-1");
    expect(getActiveCompanyId()).toBe("company-1");
  });

  it("is removed by clear", () => {
    setActiveCompanyId("company-1");

    clearActiveCompanyId();

    expect(getActiveCompanyId()).toBeNull();
  });

  it("reads null when the storage is unavailable", () => {
    vi.spyOn(Storage.prototype, "getItem").mockImplementation(() => {
      throw new Error("SecurityError");
    });

    expect(getActiveCompanyId()).toBeNull();
  });
});

describe("active company subscription", () => {
  it("tells subscribers when the company is set or cleared", () => {
    const listener = vi.fn();
    const unsubscribe = subscribeActiveCompany(listener);

    setActiveCompanyId("company-1");
    clearActiveCompanyId();
    unsubscribe();
    setActiveCompanyId("company-2");

    expect(listener).toHaveBeenCalledTimes(2);
  });

  it("follows a change made in another tab", () => {
    const listener = vi.fn();
    const unsubscribe = subscribeActiveCompany(listener);

    window.dispatchEvent(new StorageEvent("storage", { key: ACTIVE_COMPANY_KEY }));
    window.dispatchEvent(new StorageEvent("storage", { key: "other" }));
    unsubscribe();

    expect(listener).toHaveBeenCalledTimes(1);
  });

  it("re-renders the components that read it", () => {
    const { result } = renderHook(() => useActiveCompanyId());
    expect(result.current).toBeNull();

    act(() => setActiveCompanyId("company-9"));

    expect(result.current).toBe("company-9");
  });
});
