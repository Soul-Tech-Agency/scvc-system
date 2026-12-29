import { act, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { ScaleReviewBanners } from "@/components/shared/scale-review-banners";
import { scaleReviewKeys } from "@/features/weighing/api/keys";
import type { Membership } from "@/lib/permissions";
import { aCompany } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { renderInCompany } from "@/test/render";

import {
  SCALE_REVIEW_SUMMARY_KEY,
  SUMMARY_REFRESH_MS,
  canSeeScaleReviewBanners,
  canSeeScaleReviewCounter,
  scaleReviewCount,
  scaleReviewCountLabel,
} from "./scale-review-summary";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const CLERK: Membership = { role: "restricted", permissions: ["ticket:read", "ticket:update"] };

function serveCounting() {
  let calls = 0;
  server.use(
    http.get("/scale-reviews/summary", ({ response }) => {
      calls += 1;
      return response(200).json({ data: { removals: calls, changes: 0, reasons_pending: 0, months_closed: 0, can_decide: true } });
    }),
  );
  return () => calls;
}

describe("scale review summary rules", () => {
  it("lets the weighing key factory share the shell key", () => {
    expect(scaleReviewKeys.summary()).toBe(SCALE_REVIEW_SUMMARY_KEY);
  });

  it("shows banners only to the owner or ticket:update in a grain merchant", () => {
    expect(canSeeScaleReviewBanners("grain_merchant", { role: "owner", permissions: [] })).toBe(true);
    expect(canSeeScaleReviewBanners("grain_merchant", CLERK)).toBe(true);
    expect(canSeeScaleReviewBanners("grain_merchant", { role: "restricted", permissions: ["ticket:read"] })).toBe(false);
    expect(canSeeScaleReviewBanners("farm", { role: "owner", permissions: [] })).toBe(false);
    expect(canSeeScaleReviewBanners("grain_merchant", null)).toBe(false);
  });

  it("shows the counter with ticket:read in a grain merchant only", () => {
    expect(canSeeScaleReviewCounter("grain_merchant", { role: "restricted", permissions: ["ticket:read"] })).toBe(true);
    expect(canSeeScaleReviewCounter("grain_merchant", { role: "restricted", permissions: ["scale:read"] })).toBe(false);
    expect(canSeeScaleReviewCounter("farm", { role: "owner", permissions: [] })).toBe(false);
  });

  it("sums removals and changes and caps the label at 99+", () => {
    expect(scaleReviewCount(undefined)).toBe(0);
    expect(scaleReviewCount({ removals: 2, changes: 3, months_closed: 4 })).toBe(9);
    expect(scaleReviewCount({ removals: 2, changes: 3 })).toBe(5);
    expect(scaleReviewCountLabel(99)).toBe("99");
    expect(scaleReviewCountLabel(100)).toBe("99+");
  });
});

describe("scale review summary refresh", () => {
  beforeEach(() => resetNavigation());
  afterEach(() => vi.useRealTimers());

  it("refreshes when the weighing summary key is invalidated after a decision", async () => {
    const calls = serveCounting();
    const { queryClient } = renderInCompany(<ScaleReviewBanners kind="grain_merchant" membership={CLERK} />, {
      company: aCompany({ kind: "grain_merchant" }),
    });
    expect(await screen.findByText("Há 1 exclusão da balança para revisar.")).toBeInTheDocument();

    await act(() => queryClient.invalidateQueries({ queryKey: scaleReviewKeys.summary() }));

    expect(await screen.findByText("Há 2 exclusões da balança para revisar.")).toBeInTheDocument();
    expect(calls()).toBe(2);
  });

  it("refreshes when the window gets focus", async () => {
    const calls = serveCounting();
    renderInCompany(<ScaleReviewBanners kind="grain_merchant" membership={CLERK} />, {
      company: aCompany({ kind: "grain_merchant" }),
    });
    await screen.findByText("Há 1 exclusão da balança para revisar.");

    act(() => {
      document.dispatchEvent(new Event("visibilitychange", { bubbles: true }));
    });

    expect(await screen.findByText("Há 2 exclusões da balança para revisar.")).toBeInTheDocument();
    expect(calls()).toBeGreaterThanOrEqual(2);
  });

  it("refreshes every 60 seconds", async () => {
    expect(SUMMARY_REFRESH_MS).toBe(60_000);
    vi.useFakeTimers({ toFake: ["setInterval", "clearInterval"] });
    const calls = serveCounting();
    renderInCompany(<ScaleReviewBanners kind="grain_merchant" membership={CLERK} />, {
      company: aCompany({ kind: "grain_merchant" }),
    });
    await screen.findByText("Há 1 exclusão da balança para revisar.");

    await act(async () => {
      vi.advanceTimersByTime(SUMMARY_REFRESH_MS + 100);
    });

    await vi.waitFor(() => expect(calls()).toBe(2));
  });
});
