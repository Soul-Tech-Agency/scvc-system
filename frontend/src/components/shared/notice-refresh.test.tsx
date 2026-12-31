import { act } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { hideTab, showTab } from "@/features/data_export/test/tab-visibility";
import type { Membership } from "@/lib/permissions";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { renderInCompany } from "@/test/render";

import { NoticeBell } from "./notice-bell";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const OWNER: Membership = { role: "owner", permissions: [] };
const EVERY_MINUTE = ["/payment-account-changes", "/scale-reviews/summary", "/tasks/mine/notice"];
const EVERY_FIVE_MINUTES = [
  "/change-records",
  "/contracts/notices",
  "/movements/changes",
  "/period-closes/changed",
  "/period-closes/reopened",
  "/purchase-requests",
  "/sales",
  "/stock-balances",
  "/time-sheets/notices",
  "/withholding-notices",
];

describe("how often the bell reads", () => {
  const asked = new Set<string>();

  beforeEach(() => {
    resetNavigation();
    vi.useFakeTimers({ toFake: ["setInterval", "clearInterval"] });
    server.events.on("request:start", ({ request }) => {
      asked.add(new URL(request.url).pathname);
    });
  });

  afterEach(() => {
    server.events.removeAllListeners();
    showTab();
    vi.useRealTimers();
  });

  it("reads the scale, the payment accounts, and the tasks each minute, the rest every 5, and all on coming back", async () => {
    const { queryClient } = renderInCompany(<NoticeBell kind="grain_merchant" membership={OWNER} />);
    const askedBy = async (step: () => void) => {
      asked.clear();
      await act(async () => {
        step();
        await vi.waitFor(() => expect(queryClient.isFetching()).toBe(0), { timeout: 5_000 });
      });
      return [...asked].sort();
    };
    await askedBy(() => undefined);

    expect(await askedBy(() => vi.advanceTimersByTime(60_100))).toEqual(EVERY_MINUTE);
    expect(await askedBy(() => vi.advanceTimersByTime(240_000))).toEqual([...EVERY_MINUTE, ...EVERY_FIVE_MINUTES].sort());

    const onComingBack = await askedBy(() => {
      hideTab();
      showTab();
    });
    expect(onComingBack).toEqual(expect.arrayContaining([...EVERY_MINUTE, ...EVERY_FIVE_MINUTES]));
  });
});
