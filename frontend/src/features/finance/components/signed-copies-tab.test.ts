import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { BLOB_URL_LIFETIME_MS, TAB_WATCH_INTERVAL_MS, revokeWhenClosed } from "./signed-copies-section";

describe("revokeWhenClosed", () => {
  beforeEach(() => {
    vi.useFakeTimers();
  });
  afterEach(() => {
    vi.useRealTimers();
    vi.restoreAllMocks();
  });

  it("keeps the blob while the tab is open, well past a minute, and revokes it once the tab closes", () => {
    const revoke = vi.spyOn(URL, "revokeObjectURL").mockImplementation(() => undefined);
    const tab = { closed: false };
    revokeWhenClosed(tab, "blob:pdf");

    vi.advanceTimersByTime(10 * 60_000);
    expect(revoke).not.toHaveBeenCalled();

    tab.closed = true;
    vi.advanceTimersByTime(TAB_WATCH_INTERVAL_MS);
    expect(revoke).toHaveBeenCalledTimes(1);
    expect(revoke).toHaveBeenCalledWith("blob:pdf");
    vi.advanceTimersByTime(BLOB_URL_LIFETIME_MS);
    expect(revoke).toHaveBeenCalledTimes(1);
  });

  it("revokes at the hard limit even if the tab is never seen closed", () => {
    const revoke = vi.spyOn(URL, "revokeObjectURL").mockImplementation(() => undefined);
    revokeWhenClosed({ closed: false }, "blob:pdf");

    vi.advanceTimersByTime(BLOB_URL_LIFETIME_MS);

    expect(revoke).toHaveBeenCalledTimes(1);
  });
});
