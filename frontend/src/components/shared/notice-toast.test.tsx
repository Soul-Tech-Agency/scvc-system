import { act, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { toast } from "sonner";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { Toaster } from "@/components/ui/sonner";
import { hideTab, showTab } from "@/features/data_export/test/tab-visibility";
import { GATHER_MS, forgetNoticeSounds } from "@/lib/notice-sound";
import { NOTICE_SOUND_KEY } from "@/lib/notice-sound-setting";
import { SCALE_REVIEW_SUMMARY_KEY } from "@/lib/records/scale-review-summary";
import { aCompany } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { renderInCompany, restrictedTo } from "@/test/render";

import { NoticeBell } from "./notice-bell";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const CLERK = restrictedTo("ticket:read", "ticket:update");
const NOTHING = { can_decide: true, removals: 0, changes: 0, reasons_pending: 0, months_closed: 0, awaiting_links: 0, rejected: 0, possible_duplicates: 0 };
const ANY_TOAST = /avisos novos\.|para revisar\.|sem motivo\.|Aguardando vínculo\.|pelo estoque\.|mês reabrir\./;

function pass(ms: number): void {
  vi.setSystemTime(Date.now() + ms);
}

async function settle(): Promise<void> {
  await act(() => new Promise((resolve) => setTimeout(resolve, GATHER_MS + 200)));
}

async function openBellWith(counts: Partial<typeof NOTHING>) {
  server.use(
    http.get("/scale-reviews/summary", ({ response }) => response(200).json({ data: { ...NOTHING, ...counts } })),
  );
  const ui = (hasBell: boolean) => (
    <>
      <input aria-label="Campo" />
      {hasBell ? <NoticeBell kind="grain_merchant" membership={CLERK} /> : null}
      <Toaster customAriaLabel="Notificações" />
    </>
  );
  const view = renderInCompany(ui(true), { membership: CLERK });
  await waitFor(() => expect(view.queryClient.getQueryData(SCALE_REVIEW_SUMMARY_KEY)).toBeDefined());
  pass(10_000);
  return {
    leave: () => view.rerender(ui(false)),
    scale: (next: Partial<typeof NOTHING>) =>
      act(() => void view.queryClient.setQueryData(SCALE_REVIEW_SUMMARY_KEY, { ...NOTHING, ...next })),
  };
}

describe("the toast of the notices", () => {
  beforeEach(() => {
    vi.useFakeTimers({ toFake: ["Date"], now: new Date("2026-12-26T12:00:00Z") });
    resetNavigation();
  });

  afterEach(() => {
    showTab();
    act(() => void toast.dismiss());
    forgetNoticeSounds();
    vi.useRealTimers();
  });

  it("says nothing of what was there on opening, then what is new, politely and without taking the focus", async () => {
    const bell = await openBellWith({ removals: 1 });
    await settle();
    expect(screen.queryByText(ANY_TOAST)).not.toBeInTheDocument();
    const field = screen.getByRole("textbox", { name: "Campo" });
    field.focus();

    bell.scale({ removals: 2 });

    const message = await screen.findByText("Exclusões para revisar.");
    expect(message.closest("[aria-live]")).toHaveAttribute("aria-live", "polite");
    expect(field).toHaveFocus();
    pass(60_000);
    bell.scale({ removals: 2 });
    await settle();
    expect(screen.getAllByText(ANY_TOAST)).toHaveLength(1);
  });

  it("groups what arrives together, by card", async () => {
    const bell = await openBellWith({});

    bell.scale({ removals: 1, changes: 2, reasons_pending: 1, awaiting_links: 12 });

    expect(await screen.findByText("2 avisos novos.")).toBeInTheDocument();
    expect(screen.getAllByText(ANY_TOAST)).toHaveLength(1);
  });

  it("has no toast for a missing reason, nor for reviews the person cannot decide", async () => {
    const bell = await openBellWith({});

    bell.scale({ reasons_pending: 1 });
    await settle();
    pass(60_000);
    bell.scale({ can_decide: false, removals: 3 });
    await settle();

    expect(screen.queryByText(ANY_TOAST)).not.toBeInTheDocument();
  });

  it("opens the bell with the focus on the card", async () => {
    const bell = await openBellWith({ removals: 1 });
    screen.getByRole("textbox", { name: "Campo" }).focus();
    bell.scale({ removals: 1, rejected: 1 });

    await userEvent.click(await screen.findByRole("button", { name: "Ver avisos" }));

    expect(await screen.findByRole("dialog", { name: "Avisos" })).toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("link", { name: /Recusado pelo estoque/ })).toHaveFocus());
  });

  it("tells of a ticket that starts to wait for its month", async () => {
    const bell = await openBellWith({});

    bell.scale({ months_closed: 1 });

    expect(await screen.findByText("Esperando o mês reabrir.")).toBeInTheDocument();
  });

  it("tells of one more ticket where others already wait", async () => {
    const bell = await openBellWith({ awaiting_links: 3 });

    bell.scale({ awaiting_links: 4 });

    expect(await screen.findByText("Aguardando vínculo.")).toBeInTheDocument();
  });

  it("shows with the sound off", async () => {
    window.localStorage.setItem(NOTICE_SOUND_KEY, "desligado");
    const bell = await openBellWith({});

    bell.scale({ awaiting_links: 1 });

    expect(await screen.findByText("Aguardando vínculo.")).toBeInTheDocument();
  });

  it("waits for a hidden tab to be seen", async () => {
    const bell = await openBellWith({});
    hideTab();
    bell.scale({ removals: 1 });
    await settle();
    expect(screen.queryByText(ANY_TOAST)).not.toBeInTheDocument();

    act(() => showTab());

    expect(await screen.findByText("Exclusão para revisar.")).toBeInTheDocument();
  });

  it("does not repeat what another tab showed", async () => {
    const bell = await openBellWith({});
    const otherTab = new BroadcastChannel("avisos-na-tela");
    otherTab.postMessage([{ key: `${aCompany().id}:scale-removals`, count: 1, at: Date.now() }]);
    await settle();

    pass(40_000);
    bell.scale({ removals: 1 });
    await settle();
    expect(screen.queryByText(ANY_TOAST)).not.toBeInTheDocument();

    pass(60_000);
    bell.scale({ removals: 2 });
    expect(await screen.findByText("Exclusões para revisar.")).toBeInTheDocument();
    otherTab.close();
  });

  it("leaves with the bell of its company", async () => {
    const bell = await openBellWith({});
    bell.scale({ removals: 1 });
    await screen.findByText("Exclusão para revisar.");

    bell.leave();

    await waitFor(() => expect(screen.queryByText("Exclusão para revisar.")).not.toBeInTheDocument());
  });
});
