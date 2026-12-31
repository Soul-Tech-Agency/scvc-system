import { onlineManager } from "@tanstack/react-query";
import { act, fireEvent, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { hideTab, showTab } from "@/features/data_export/test/tab-visibility";
import { aFiscalProfile } from "@/features/fiscal/test/factories";
import { GATHER_MS, forgetNoticeSounds } from "@/lib/notice-sound";
import { NOTICE_SOUND_KEY } from "@/lib/notice-sound-setting";
import { forgetNoticeTones } from "@/lib/notice-tones";
import type { Membership } from "@/lib/permissions";
import { fiscalProfileKeys } from "@/lib/records/fiscal-profile";
import { SCALE_REVIEW_SUMMARY_KEY } from "@/lib/records/scale-review-summary";
import { installAudio } from "@/test/audio";
import { aCompany, aScaleReviewSummary } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { renderInCompany, restrictedTo } from "@/test/render";

import { NoticeBell, type PurgeReading } from "./notice-bell";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const OWNER: Membership = { role: "owner", permissions: [] };
const FAR = "2099-01-10T12:00:00Z";
const EXPIRED = "2020-01-10T12:00:00Z";
const SOUND_SWITCH = "Som dos avisos";

const LISTS = [
  "removals",
  "changes",
  "reasons_pending",
  "months_closed",
  "awaiting_links",
  "rejected",
  "possible_duplicates",
  "awaiting_approval",
  "single_discounts",
] as const;

type Counts = {
  removals?: number;
  changes?: number;
  reasons_pending?: number;
  months_closed?: number;
  awaiting_links?: number;
  rejected?: number;
  possible_duplicates?: number;
  awaiting_approval?: number;
};

function summary(counts: Counts = {}) {
  return { can_decide: true, removals: 0, changes: 0, reasons_pending: 0, months_closed: 0, awaiting_links: 0, rejected: 0, possible_duplicates: 0, ...counts };
}

function profile(expiresAt: string) {
  return aFiscalProfile({ certificate: { owner: "BOA SAFRA", expires_at: expiresAt } });
}

function pass(ms: number): void {
  vi.setSystemTime(Date.now() + ms);
}

async function settle(): Promise<void> {
  await act(() => new Promise((resolve) => setTimeout(resolve, GATHER_MS + 100)));
}

function goOffline(): void {
  act(() => {
    vi.spyOn(navigator, "onLine", "get").mockReturnValue(false);
    window.dispatchEvent(new Event("offline"));
  });
}

function goOnline(): void {
  act(() => {
    vi.spyOn(navigator, "onLine", "get").mockReturnValue(true);
    window.dispatchEvent(new Event("online"));
  });
}

async function openBellWith(
  counts: Counts,
  {
    expiresAt = FAR,
    purge,
    membership = OWNER,
  }: { expiresAt?: string; purge?: PurgeReading; membership?: Membership } = {},
) {
  server.use(
    http.get("/fiscal-profile", ({ response }) => response(200).json({ data: profile(expiresAt) })),
    http.get("/scale-reviews/summary", ({ response }) => response(200).json({ data: summary(counts) })),
  );
  const view = renderInCompany(<NoticeBell kind="grain_merchant" membership={membership} purge={purge} />);
  await waitFor(() => {
    expect(view.queryClient.getQueryData(SCALE_REVIEW_SUMMARY_KEY)).toBeDefined();
    if (membership === OWNER) expect(view.queryClient.getQueryData(fiscalProfileKeys.detail())).toBeDefined();
  });
  pass(10_000);
  return {
    ...view,
    scale: (next: Counts) => act(() => void view.queryClient.setQueryData(SCALE_REVIEW_SUMMARY_KEY, summary(next))),
    certificate: (at: string) => act(() => void view.queryClient.setQueryData(fiscalProfileKeys.detail(), profile(at))),
    purge: (reading: PurgeReading) =>
      view.rerender(<NoticeBell kind="grain_merchant" membership={OWNER} purge={reading} />),
  };
}

describe("the sound of the notices", () => {
  beforeEach(() => {
    vi.useFakeTimers({ toFake: ["Date"], now: new Date("2026-12-26T12:00:00Z") });
    resetNavigation();
    goOnline();
    onlineManager.setOnline(true);
  });

  afterEach(() => {
    showTab();
    forgetNoticeSounds();
    forgetNoticeTones();
    vi.useRealTimers();
    vi.unstubAllGlobals();
    vi.restoreAllMocks();
  });

  it("is silent for what was already there when the screen opened", async () => {
    const { tones } = installAudio();
    fireEvent.click(document.body);
    await openBellWith({ removals: 3, reasons_pending: 2 }, { expiresAt: EXPIRED, purge: { isScheduled: true, readAt: 1 } });
    fireEvent.click(document.body);
    await settle();

    expect(await screen.findByRole("button", { name: "Avisos: 3" })).toBeInTheDocument();
    expect(tones).toEqual([]);
  });

  it("sounds when a notice appears and when its number goes up, and not when it stays or goes down", async () => {
    const { tones } = installAudio();
    const bell = await openBellWith({});
    fireEvent.click(document.body);

    bell.scale({ removals: 1 });
    await settle();
    expect(tones).toEqual(["notice"]);

    pass(60_000);
    bell.scale({ removals: 1 });
    await settle();
    expect(tones).toEqual(["notice"]);

    pass(60_000);
    bell.scale({ removals: 2 });
    await settle();
    expect(tones).toEqual(["notice", "notice"]);

    pass(60_000);
    bell.scale({ removals: 1 });
    await settle();
    pass(60_000);
    bell.scale({});
    await settle();
    expect(tones).toEqual(["notice", "notice"]);
  });

  it("sounds in a hidden tab at once, and not again for the same notice or on coming back", async () => {
    const { tones } = installAudio();
    const bell = await openBellWith({});
    fireEvent.click(document.body);
    hideTab();
    const timers = vi.spyOn(window, "setTimeout");

    bell.scale({ removals: 1 });
    await waitFor(() => expect(tones).toEqual(["notice"]));
    expect(timers).not.toHaveBeenCalledWith(expect.any(Function), GATHER_MS);

    pass(60_000);
    bell.scale({ removals: 1 });
    await settle();
    act(() => showTab());
    await settle();
    expect(tones).toEqual(["notice"]);
  });

  it("sounds for each ticket that joins a list where others already wait, and not when it stays or one leaves", async () => {
    const { tones } = installAudio();
    const waiting = { awaiting_links: 3, rejected: 2, months_closed: 1, possible_duplicates: 1, awaiting_approval: 4 };
    const bell = await openBellWith(waiting);
    fireEvent.click(document.body);

    const lists = Object.keys(waiting) as (keyof typeof waiting)[];
    for (const [index, list] of lists.entries()) {
      waiting[list] += 1;
      pass(60_000);
      bell.scale(waiting);
      await settle();
      expect(tones).toHaveLength(index + 1);
    }

    pass(60_000);
    bell.scale(waiting);
    await settle();
    pass(60_000);
    bell.scale({ ...waiting, awaiting_links: 1 });
    await settle();
    expect(tones).toHaveLength(lists.length);
  });

  it("sounds for the ticket that takes the place of another in each list of the scale, once", async () => {
    const { tones } = installAudio();
    const waiting: Partial<Record<(typeof LISTS)[number], string[]>> = {};
    for (const list of LISTS) waiting[list] = ["stays", "leaves"];
    const bell = await openBellWith(aScaleReviewSummary(waiting));
    fireEvent.click(document.body);

    for (const [index, list] of LISTS.entries()) {
      waiting[list] = ["enters", "stays"];
      pass(60_000);
      bell.scale(aScaleReviewSummary(waiting));
      await settle();
      expect(tones).toHaveLength(index + 1);
    }

    pass(60_000);
    bell.scale(aScaleReviewSummary(waiting));
    await settle();
    expect(tones).toHaveLength(LISTS.length);
  });

  it("goes by the number when a list comes cut, so an older ticket that shows up in it is silent", async () => {
    const { tones } = installAudio();
    const tickets = Array.from({ length: 202 }, (_, index) => `ticket-${index}`);
    const cut = (first: number, total: number) => ({
      ...aScaleReviewSummary({ awaiting_links: tickets.slice(first, first + 200) }),
      awaiting_links: total,
    });
    const bell = await openBellWith(cut(1, 201));
    fireEvent.click(document.body);

    pass(60_000);
    bell.scale(cut(2, 201));
    await settle();
    expect(tones).toEqual([]);

    pass(60_000);
    bell.scale(cut(0, 202));
    await settle();
    expect(tones).toEqual(["notice"]);
  });

  it("is silent for the discounts already there when the API starts to count them, then sounds for the next", async () => {
    const { tones } = installAudio();
    const bell = await openBellWith({});
    fireEvent.click(document.body);

    pass(60_000);
    bell.scale(aScaleReviewSummary({ single_discounts: ["first", "second"] }));
    await settle();
    expect(tones).toEqual([]);

    pass(60_000);
    bell.scale(aScaleReviewSummary({ single_discounts: ["third", "first", "second"] }));
    await settle();
    expect(tones).toEqual(["notice"]);
  });

  it("is silent for a manual ticket whose approval is not for the person to give", async () => {
    const { tones } = installAudio();
    const bell = await openBellWith({}, { membership: restrictedTo("ticket:read") });
    fireEvent.click(document.body);

    bell.scale(aScaleReviewSummary({ awaiting_approval: ["waits"] }));
    await settle();

    expect(tones).toEqual([]);
  });

  it("sounds once for a certificate that comes near its expiry, not again each day, and seriously when it expires", async () => {
    const { tones } = installAudio();
    const bell = await openBellWith({});
    fireEvent.click(document.body);

    bell.certificate("2027-01-20T12:00:00Z");
    await settle();
    pass(60_000);
    bell.certificate("2027-01-01T12:00:00Z");
    await settle();
    expect(tones).toEqual(["notice"]);

    pass(60_000);
    bell.certificate(EXPIRED);
    await settle();
    expect(tones).toEqual(["notice", "urgent"]);
  });

  it("makes one sound for several together, the serious one", async () => {
    const { tones } = installAudio();
    const bell = await openBellWith({});
    fireEvent.click(document.body);

    bell.scale({ removals: 4, changes: 2, reasons_pending: 1 });
    bell.certificate(EXPIRED);
    await settle();

    expect(tones).toEqual(["urgent"]);
  });

  it("sounds seriously for a company to be erased", async () => {
    const { tones } = installAudio();
    const bell = await openBellWith({}, { purge: { isScheduled: false, readAt: 1 } });
    fireEvent.click(document.body);

    bell.purge({ isScheduled: true, readAt: 2 });
    await settle();
    bell.purge({ isScheduled: true, readAt: 3 });
    await settle();

    expect(tones).toEqual(["urgent"]);
  });

  it("sounds when the connection falls, at most once a minute", async () => {
    const { tones } = installAudio();
    await openBellWith({});
    fireEvent.click(document.body);

    for (let fall = 0; fall < 4; fall += 1) {
      goOffline();
      await settle();
      pass(10_000);
      goOnline();
      pass(5_000);
    }
    expect(tones).toEqual(["urgent"]);

    pass(5_000);
    goOffline();
    await settle();
    expect(tones).toEqual(["urgent", "urgent"]);
  });

  it("starts again in silence when the bell opens for another company", async () => {
    const { tones } = installAudio();
    const first = await openBellWith({ removals: 1 });
    fireEvent.click(document.body);
    first.unmount();

    await openBellWith({ removals: 9 });
    await settle();

    expect(tones).toEqual([]);
  });

  it("has a switch, on at first, that works with the keyboard and stays off in this browser", async () => {
    const { tones } = installAudio();
    const bell = await openBellWith({});
    await userEvent.click(screen.getByRole("button", { name: "Avisos" }));
    const control = await screen.findByRole("switch", { name: SOUND_SWITCH });
    expect(control).toBeChecked();
    expect(control).toHaveAccessibleDescription("Desligado, os avisos continuam aparecendo, sem som. Vale só neste aparelho.");

    control.focus();
    await userEvent.keyboard(" ");
    expect(control).not.toBeChecked();
    expect(window.localStorage.getItem(NOTICE_SOUND_KEY)).not.toBeNull();
    bell.scale({ removals: 1 });
    goOffline();
    await settle();
    expect(tones).toEqual([]);
    expect(screen.getByText("Exclusão para revisar")).toBeInTheDocument();
    goOnline();

    await userEvent.keyboard(" ");
    expect(control).toBeChecked();
    await settle();
    expect(tones).toEqual([]);

    pass(60_000);
    bell.scale({ removals: 2 });
    await settle();
    expect(tones).toEqual(["notice"]);
  });

  it("opens no audio while the switch is off", async () => {
    window.localStorage.setItem(NOTICE_SOUND_KEY, "desligado");
    const { contexts } = installAudio();
    await openBellWith({});

    fireEvent.click(document.body);
    await settle();

    expect(contexts).toHaveLength(0);
  });

  it("is silent before the first click or key, shows the notice, and does not sound late", async () => {
    const logged = vi.spyOn(console, "error").mockImplementation(() => undefined);
    const { tones, contexts } = installAudio();
    const bell = await openBellWith({});

    bell.scale({ removals: 1 });
    await settle();
    expect(contexts).toHaveLength(0);
    expect(screen.getByRole("button", { name: "Avisos: 1" })).toBeInTheDocument();

    fireEvent.keyDown(document.body, { key: "Tab" });
    await settle();
    expect(tones).toEqual([]);
    expect(logged).not.toHaveBeenCalled();
  });

  it("is silent, with no error, when the browser keeps the audio blocked or has none", async () => {
    const logged = vi.spyOn(console, "error").mockImplementation(() => undefined);
    const { tones } = installAudio({ isBlocked: true });
    const bell = await openBellWith({});
    fireEvent.click(document.body);
    bell.scale({ removals: 1 });
    await settle();
    await settle();
    expect(tones).toEqual([]);

    vi.stubGlobal("AudioContext", undefined);
    fireEvent.click(document.body);
    bell.scale({ removals: 2 });
    await settle();
    expect(screen.getByRole("button", { name: "Avisos: 1" })).toBeInTheDocument();
    expect(logged).not.toHaveBeenCalled();
  });

  it("does not repeat what another tab already sounded", async () => {
    const { tones } = installAudio();
    const bell = await openBellWith({});
    fireEvent.click(document.body);
    const otherTab = new BroadcastChannel("som-dos-avisos");
    const companyId = aCompany().id;
    otherTab.postMessage({
      tone: "notice",
      at: Date.now(),
      heard: [{ key: `${companyId}:scale-removals`, count: 1, at: Date.now() }],
    });
    await settle();

    pass(40_000);
    bell.scale({ removals: 1 });
    await settle();
    expect(tones).toEqual([]);

    pass(60_000);
    bell.scale({ removals: 2 });
    await settle();
    expect(tones).toEqual(["notice"]);
    otherTab.close();
  });
});
