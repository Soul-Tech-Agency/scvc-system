import { act, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { NoticeBell } from "@/components/shared/notice-bell";
import { hideTab, showTab } from "@/features/data_export/test/tab-visibility";
import { scaleReviewKeys } from "@/features/weighing/api/keys";
import { NOTICE_SOUND_KEY } from "@/lib/notice-sound-setting";
import type { Membership } from "@/lib/permissions";
import { aCompany, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { renderInCompany } from "@/test/render";

import {
  SCALE_REVIEW_SUMMARY_KEY,
  SUMMARY_REFRESH_MS,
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
      return response(200).json({ data: {
          removals: calls,
          changes: 0,
          reasons_pending: 0,
          months_closed: 0,
          awaiting_links: 0,
          rejected: 0,
          possible_duplicates: 0,
          can_decide: true,
        } });
    }),
  );
  return () => calls;
}

describe("scale review summary rules", () => {
  it("lets the weighing key factory share the shell key", () => {
    expect(scaleReviewKeys.summary()).toBe(SCALE_REVIEW_SUMMARY_KEY);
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
    const { queryClient } = renderInCompany(<NoticeBell kind="grain_merchant" membership={CLERK} />, {
      company: aCompany({ kind: "grain_merchant" }),
    });
    await userEvent.click(await screen.findByRole("button", { name: "Avisos: 1" }));
    expect(await screen.findByText("1 exclusão")).toBeInTheDocument();

    await act(() => queryClient.invalidateQueries({ queryKey: scaleReviewKeys.summary() }));

    expect(await screen.findByText("2 exclusões")).toBeInTheDocument();
    expect(calls()).toBe(2);
  });

  it("refreshes when the window gets focus", async () => {
    const calls = serveCounting();
    renderInCompany(<NoticeBell kind="grain_merchant" membership={CLERK} />, {
      company: aCompany({ kind: "grain_merchant" }),
    });
    await userEvent.click(await screen.findByRole("button", { name: "Avisos: 1" }));
    await screen.findByText("1 exclusão");

    act(() => {
      document.dispatchEvent(new Event("visibilitychange", { bubbles: true }));
    });

    expect(await screen.findByText("2 exclusões")).toBeInTheDocument();
    expect(calls()).toBeGreaterThanOrEqual(2);
  });

  it("refreshes every 30 seconds", async () => {
    expect(SUMMARY_REFRESH_MS).toBe(30_000);
    vi.useFakeTimers({ toFake: ["setInterval", "clearInterval"] });
    const calls = serveCounting();
    renderInCompany(<NoticeBell kind="grain_merchant" membership={CLERK} />, {
      company: aCompany({ kind: "grain_merchant" }),
    });
    await userEvent.click(await screen.findByRole("button", { name: "Avisos: 1" }));
    await screen.findByText("1 exclusão");

    await act(async () => {
      vi.advanceTimersByTime(SUMMARY_REFRESH_MS + 100);
    });

    await vi.waitFor(() => expect(calls()).toBe(2));
  });

  describe("in a hidden tab", () => {
    beforeEach(() => vi.useFakeTimers({ toFake: ["setInterval", "clearInterval"] }));
    afterEach(() => showTab());

    async function next(ms: number): Promise<void> {
      await act(async () => {
        vi.advanceTimersByTime(ms);
        await new Promise((resolve) => setTimeout(resolve, 100));
      });
    }

    const nextMinute = () => next(60_100);

    it("goes on every 60 seconds with the sound on", async () => {
      const calls = serveCounting();
      renderInCompany(<NoticeBell kind="grain_merchant" membership={CLERK} />);
      await screen.findByRole("button", { name: "Avisos: 1" });
      hideTab();

      await nextMinute();
      await vi.waitFor(() => expect(calls()).toBe(2));
      await next(SUMMARY_REFRESH_MS + 100);
      expect(calls()).toBe(2);
      await next(SUMMARY_REFRESH_MS);
      await vi.waitFor(() => expect(calls()).toBe(3));
    });

    it("stops with the sound off, and reads again on coming back", async () => {
      window.localStorage.setItem(NOTICE_SOUND_KEY, "desligado");
      const calls = serveCounting();
      renderInCompany(<NoticeBell kind="grain_merchant" membership={CLERK} />);
      await screen.findByRole("button", { name: "Avisos: 1" });
      hideTab();

      await nextMinute();
      await nextMinute();
      expect(calls()).toBe(1);

      act(() => showTab());
      await vi.waitFor(() => expect(calls()).toBe(2));
    });

    it("asks nothing without the permission", async () => {
      const calls = serveCounting();
      renderInCompany(<NoticeBell kind="grain_merchant" membership={{ role: "restricted", permissions: ["scale:read"] }} />);
      hideTab();

      await nextMinute();

      expect(calls()).toBe(0);
    });

    it("stops asking once the session ended", async () => {
      let calls = 0;
      server.use(
        http.get("/scale-reviews/summary", ({ response }) => {
          calls += 1;
          return calls === 1
            ? response(200).json({
                data: {
                  removals: 1,
                  changes: 0,
                  reasons_pending: 0,
                  months_closed: 0,
                  awaiting_links: 0,
                  rejected: 0,
                  possible_duplicates: 0,
                  can_decide: true,
                },
              })
            : response(401).json(errorBody("unauthenticated", "Sua sessão terminou. Entre de novo para continuar."));
        }),
      );
      renderInCompany(<NoticeBell kind="grain_merchant" membership={CLERK} />);
      await screen.findByRole("button", { name: "Avisos: 1" });
      hideTab();

      await nextMinute();
      await vi.waitFor(() => expect(calls).toBe(2));
      await nextMinute();
      await nextMinute();

      expect(calls).toBe(2);
    });

    it("asks once a minute after an error, with no extra tries", async () => {
      let calls = 0;
      server.use(
        http.get("/scale-reviews/summary", ({ response }) => {
          calls += 1;
          return response(500).json(errorBody("internal", "Erro interno. Tente novamente."));
        }),
      );
      renderInCompany(<NoticeBell kind="grain_merchant" membership={CLERK} />);
      await vi.waitFor(() => expect(calls).toBe(1));
      hideTab();

      await nextMinute();
      await vi.waitFor(() => expect(calls).toBe(2));
      await nextMinute();
      await vi.waitFor(() => expect(calls).toBe(3));
    });
  });
});
