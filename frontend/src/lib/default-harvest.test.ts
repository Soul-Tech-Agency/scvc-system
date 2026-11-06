import { afterEach, describe, expect, it, vi } from "vitest";

import {
  defaultHarvestKey,
  getDefaultHarvestId,
  setDefaultHarvestId,
  subscribeDefaultHarvest,
} from "./default-harvest";

const ana = { userId: "user-ana", companyId: "company-1" };

afterEach(() => {
  vi.restoreAllMocks();
});

describe("default harvest store", () => {
  it("is null (all harvests) when nothing was chosen", () => {
    expect(getDefaultHarvestId(ana)).toBeNull();
  });

  it("keeps one choice per user and company", () => {
    setDefaultHarvestId(ana, "harvest-1");
    setDefaultHarvestId({ ...ana, companyId: "company-2" }, "harvest-9");

    expect(window.localStorage.getItem(defaultHarvestKey(ana))).toBe("harvest-1");
    expect(getDefaultHarvestId(ana)).toBe("harvest-1");
    expect(getDefaultHarvestId({ ...ana, companyId: "company-2" })).toBe("harvest-9");
    expect(getDefaultHarvestId({ userId: "user-bia", companyId: "company-1" })).toBeNull();
  });

  it("removes the choice when all harvests are chosen", () => {
    setDefaultHarvestId(ana, "harvest-1");

    setDefaultHarvestId(ana, null);

    expect(window.localStorage.getItem(defaultHarvestKey(ana))).toBeNull();
    expect(getDefaultHarvestId(ana)).toBeNull();
  });

  it("reads all harvests and writes nothing when the storage is blocked", () => {
    vi.spyOn(Storage.prototype, "getItem").mockImplementation(() => {
      throw new Error("SecurityError");
    });
    vi.spyOn(Storage.prototype, "setItem").mockImplementation(() => {
      throw new Error("QuotaExceededError");
    });
    const listener = vi.fn();
    const unsubscribe = subscribeDefaultHarvest(listener);

    expect(() => setDefaultHarvestId(ana, "harvest-1")).not.toThrow();
    expect(getDefaultHarvestId(ana)).toBeNull();
    expect(listener).toHaveBeenCalledTimes(1);
    unsubscribe();
  });

  it("tells subscribers about changes in this tab and in other tabs", () => {
    const listener = vi.fn();
    const unsubscribe = subscribeDefaultHarvest(listener);

    setDefaultHarvestId(ana, "harvest-1");
    window.dispatchEvent(new StorageEvent("storage", { key: defaultHarvestKey(ana), newValue: "harvest-2" }));
    window.dispatchEvent(new StorageEvent("storage", { key: "active_company_id", newValue: "company-2" }));
    window.dispatchEvent(new StorageEvent("storage", { key: null }));
    unsubscribe();
    setDefaultHarvestId(ana, null);

    expect(listener).toHaveBeenCalledTimes(3);
  });
});
