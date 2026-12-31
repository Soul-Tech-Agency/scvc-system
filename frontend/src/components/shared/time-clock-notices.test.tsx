import { act, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { toast } from "sonner";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { Toaster } from "@/components/ui/sonner";
import { forgetNoticeSounds } from "@/lib/notice-sound";
import type { Membership } from "@/lib/permissions";
import { TIME_CLOCK_NOTICES_KEY, type TimeClockNotices } from "@/lib/records/time-clock-notices";
import { aCompany } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { renderInCompany } from "@/test/render";

import { NoticeBell } from "./notice-bell";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const EDITOR: Membership = { role: "restricted", permissions: ["time_punch:read", "time_punch:update"] };

function body(data: Partial<TimeClockNotices["data"]>): TimeClockNotices {
  return { data: { incomplete: [], own_adjustments: [], own_closings: [], own_expected_changes: [], ...data } };
}

function serve(data: Partial<TimeClockNotices["data"]>) {
  let calls = 0;
  server.use(
    http.get("/time-sheets/notices", ({ response }) => {
      calls += 1;
      return response(200).json(body(data));
    }),
  );
  return () => calls;
}

function renderBell(membership: Membership) {
  return renderInCompany(<NoticeBell kind="farm" membership={membership} />, { company: aCompany({ kind: "farm" }) });
}

const day = (employee_name: string, date: string) => ({ employee_id: `e-${employee_name}`, employee_name, date });

describe("the time clock in the bell", () => {
  beforeEach(() => resetNavigation());

  it("puts the incomplete days in one card, with the count and the first names", async () => {
    serve({
      incomplete: [
        day("José", "2026-10-19"),
        day("José", "2026-10-16"),
        day("Maria", "2026-10-15"),
        day("Antônio", "2026-10-14"),
      ],
    });
    renderBell(EDITOR);

    await userEvent.click(await screen.findByRole("button", { name: "Avisos: 1" }));

    expect(screen.getByRole("link", { name: /Marcações incompletas/ })).toHaveAttribute("href", "/ponto");
    expect(
      screen.getByText("Falta a saída: José em 19/10/2026, José em 16/10/2026, Maria em 15/10/2026 e mais 1."),
    ).toBeInTheDocument();
  });

  it("tells who changed his own punch or closed his own month, before, after and why", async () => {
    const own = { user_name: "José", reason: "Esqueci de bater", adjusted_at: "2026-10-17T12:00:00Z" };
    serve({
      own_adjustments: [
        { ...own, id: "a1", kind: "change", before: "2026-10-16T10:58:00Z", after: "2026-10-16T10:50:00Z" },
        { ...own, id: "a2", kind: "add", before: null, after: "2026-10-16T20:30:00Z" },
        { ...own, id: "a3", kind: "disregard", before: "2026-10-16T11:01:00Z", after: null },
      ],
      own_closings: [{ id: "c1", user_name: "José", month: "2026-10", closed_at: "2026-11-03T12:00:00Z" }],
    });
    renderBell(EDITOR);

    await userEvent.click(await screen.findByRole("button", { name: "Avisos: 4" }));

    expect(
      screen.getByText(
        "José mudou de 16/10/2026 às 07:58 para 16/10/2026 às 07:50. Feito em 17/10/2026 às 09:00. Motivo: Esqueci de bater",
      ),
    ).toBeInTheDocument();
    for (const change of ["incluiu 16/10/2026 às 17:30", "desconsiderou 16/10/2026 às 08:01"]) {
      expect(
        screen.getByText(`José ${change}. Feito em 17/10/2026 às 09:00. Motivo: Esqueci de bater`),
      ).toBeInTheDocument();
    }
    expect(screen.getByText("José fechou 10/2026 em 03/11/2026 às 09:00.")).toBeInTheDocument();
  });

  it("tells who changed his own expected hours or his own absence, with the days", async () => {
    const own = { user_name: "José", removed: false, ends_on: null };
    serve({
      own_expected_changes: [
        { ...own, subject: "schedule", starts_on: "2026-10-01", changed_at: "2026-10-17T12:00:00Z" },
        { ...own, subject: "schedule", removed: true, starts_on: "2026-09-01", changed_at: "2026-10-17T12:01:00Z" },
        {
          ...own,
          subject: "absence",
          starts_on: "2026-10-19",
          ends_on: "2026-10-30",
          changed_at: "2026-10-17T12:02:00Z",
        },
        {
          ...own,
          subject: "absence",
          removed: true,
          starts_on: "2026-10-14",
          ends_on: "2026-10-14",
          changed_at: "2026-10-17T12:03:00Z",
        },
      ],
    });
    renderBell(EDITOR);

    await userEvent.click(await screen.findByRole("button", { name: "Avisos: 4" }));

    expect(screen.getByRole("link", { name: /Registrou a própria ausência/ })).toHaveAttribute("href", "/ponto");
    for (const text of [
      "José mudou o próprio horário previsto, a partir de 01/10/2026. Feito em 17/10/2026 às 09:00.",
      "José removeu o próprio horário previsto, que valia a partir de 01/09/2026. Feito em 17/10/2026 às 09:01.",
      "José registrou a própria ausência, de 19/10/2026 a 30/10/2026. Feito em 17/10/2026 às 09:02.",
      "José removeu a própria ausência, em 14/10/2026. Feito em 17/10/2026 às 09:03.",
    ]) {
      expect(screen.getByText(text)).toBeInTheDocument();
    }
  });

  describe("when another change arrives", () => {
    const ADJUSTMENT = {
      id: "a1",
      user_name: "Ana",
      kind: "change" as const,
      before: "2026-10-12T10:58:00Z",
      after: "2026-10-12T10:50:00Z",
      reason: "Esqueci de bater",
      adjusted_at: "2026-10-12T12:00:00Z",
    };
    const SCHEDULE = {
      user_name: "Ana",
      subject: "schedule" as const,
      removed: false,
      starts_on: "2026-10-01",
      ends_on: null,
      changed_at: "2026-10-13T12:00:00.123456Z",
    };
    const ABSENCE = {
      ...SCHEDULE,
      subject: "absence" as const,
      starts_on: "2026-10-19",
      ends_on: "2026-10-30",
      changed_at: "2026-10-14T12:00:00Z",
    };

    beforeEach(() => vi.useFakeTimers({ toFake: ["Date"], now: new Date("2026-10-14T11:00:00Z") }));

    afterEach(() => {
      act(() => void toast.dismiss());
      forgetNoticeSounds();
      vi.useRealTimers();
    });

    async function openedWith(data: Partial<TimeClockNotices["data"]>) {
      serve(data);
      const { queryClient } = renderInCompany(
        <>
          <NoticeBell kind="farm" membership={EDITOR} />
          <Toaster customAriaLabel="Notificações" />
        </>,
        { company: aCompany({ kind: "farm" }) },
      );
      await waitFor(() => expect(queryClient.getQueryData(TIME_CLOCK_NOTICES_KEY)).toBeDefined());
      vi.setSystemTime(new Date("2026-10-14T12:01:00Z"));
      return (next: Partial<TimeClockNotices["data"]>) =>
        act(() => void queryClient.setQueryData(TIME_CLOCK_NOTICES_KEY, body(next)));
    }

    it("speaks of the newest one, and opens the bell on it, above the older ones", async () => {
      const arrive = await openedWith({ own_adjustments: [ADJUSTMENT] });

      arrive({ own_adjustments: [ADJUSTMENT], own_expected_changes: [ABSENCE] });

      expect(await screen.findByText("Registrou a própria ausência.")).toBeInTheDocument();
      await userEvent.click(screen.getByRole("button", { name: "Ver avisos" }));
      const newest = await screen.findByRole("link", { name: /Registrou a própria ausência/ });
      await waitFor(() => expect(newest).toHaveFocus());
      const older = screen.getByRole("link", { name: /Ajuste no próprio ponto/ });
      expect(newest.compareDocumentPosition(older)).toBe(Node.DOCUMENT_POSITION_FOLLOWING);
    });

    it("tells again of the same schedule when it is changed again", async () => {
      const arrive = await openedWith({ own_expected_changes: [SCHEDULE] });

      arrive({ own_expected_changes: [{ ...SCHEDULE, changed_at: "2026-10-14T12:00:00.654321Z" }] });

      expect(await screen.findByText("Mudou o próprio horário previsto.")).toBeInTheDocument();
    });
  });

  it("asks for nothing to who does not edit the punches", async () => {
    const calls = serve({ incomplete: [day("José", "2026-10-16")] });
    renderBell({ role: "restricted", permissions: ["time_punch:read"] });

    await userEvent.click(screen.getByRole("button", { name: "Avisos" }));

    expect(await screen.findByText("Nenhum aviso.")).toBeInTheDocument();
    expect(calls()).toBe(0);
  });
});
