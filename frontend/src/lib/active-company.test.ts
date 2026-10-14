import { describe, expect, it, vi } from "vitest";

import {
  ACTIVE_COMPANY_KEY,
  clearActiveCompanyId,
  getActiveCompanyId,
  setActiveCompanyId,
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
