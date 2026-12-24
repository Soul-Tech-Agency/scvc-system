import { act, renderHook } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";

import { PRINT_FRAME_LIFETIME_MS, usePdfFile } from "./use-pdf-file";

afterEach(() => {
  vi.useRealTimers();
  vi.restoreAllMocks();
});

describe("usePdfFile", () => {
  it("removes the print frame and revokes its URL even when the frame never loads", async () => {
    vi.useFakeTimers();
    vi.spyOn(URL, "createObjectURL").mockReturnValue("blob:pdf");
    const revoke = vi.spyOn(URL, "revokeObjectURL").mockImplementation(() => undefined);
    const { result } = renderHook(() => usePdfFile(async () => ({ blob: new Blob(["%PDF"], { type: "application/pdf" }), fileName: null })));
    await act(async () => {
      await result.current.print();
    });
    expect(document.querySelector("iframe")).not.toBeNull();
    act(() => {
      vi.advanceTimersByTime(PRINT_FRAME_LIFETIME_MS);
    });
    expect(document.querySelector("iframe")).toBeNull();
    expect(revoke).toHaveBeenCalledWith("blob:pdf");
  });
});
