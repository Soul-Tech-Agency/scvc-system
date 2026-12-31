import { act, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { toast } from "sonner";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { Toaster } from "@/components/ui/sonner";
import type { CompanyKind } from "@/lib/navigation";
import { forgetNoticeSounds } from "@/lib/notice-sound";
import { todayInBrasilia } from "@/lib/period";
import type { Membership } from "@/lib/permissions";
import { farmExitKeys, type GrainMerchantExits } from "@/lib/records/farm-exits";
import { TASK_NOTICE_KEY } from "@/lib/records/task-notice";
import { aCompany } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { renderInCompany, restrictedTo } from "@/test/render";

import { NoticeBell } from "./notice-bell";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

function aMerchant(name: string, recent_count: number | null): GrainMerchantExits {
  return { name, status: recent_count === null ? "forbidden" : "ok", recent_count, more: false, lines: [] };
}

function serve(read: () => GrainMerchantExits[]) {
  const asked: (string | null)[][] = [];
  server.use(
    http.get("/movements/at-grain-merchants", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      asked.push([query.get("from"), query.get("to")]);
      return response(200).json({ data: read() });
    }),
  );
  return asked;
}

function renderBell(kind: CompanyKind = "farm", membership: Membership = restrictedTo("movement:read")) {
  return renderInCompany(
    <>
      <NoticeBell kind={kind} membership={membership} />
      <Toaster customAriaLabel="Notificações" />
    </>,
    { company: aCompany({ kind }) },
  );
}

describe("the farm's grain that left the cerealista, in the bell", () => {
  beforeEach(() => resetNavigation());

  afterEach(() => {
    act(() => void toast.dismiss());
    forgetNoticeSounds();
  });

  it("shows one card for every cerealista the person can read, with the way to the page", async () => {
    const asked = serve(() => [
      aMerchant("Cerealista Exemplo", 2),
      aMerchant("Armazém Modelo", null),
      aMerchant("Silos Modelo", 1),
    ]);
    renderBell();

    await userEvent.click(await screen.findByRole("button", { name: "Avisos: 1" }));

    expect(
      screen.getByRole("link", {
        name: /^Fazenda: ?Saídas de grão na cerealista, 3\. ?3 cargas da fazenda nos últimos 7 dias\.$/,
      }),
    ).toHaveAttribute("href", "/estoque/saidas-na-cerealista");
    expect(asked[0].map((instant) => instant?.slice(0, 10))).toEqual([todayInBrasilia(), todayInBrasilia()]);
  });

  it("writes one load in the singular", async () => {
    serve(() => [aMerchant("Cerealista Exemplo", 1)]);
    renderBell();

    await userEvent.click(await screen.findByRole("button", { name: "Avisos: 1" }));

    expect(screen.getByText("1 carga da fazenda nos últimos 7 dias.")).toBeInTheDocument();
  });

  it("shows no card with zero, nor for who can't read the cerealista", async () => {
    serve(() => [aMerchant("Cerealista Exemplo", 0), aMerchant("Armazém Modelo", null)]);
    const { queryClient } = renderBell();
    await waitFor(() => expect(queryClient.getQueryData(farmExitKeys.recent())).toBeDefined());

    await userEvent.click(screen.getByRole("button", { name: "Avisos" }));

    expect(await screen.findByText("Nenhum aviso.")).toBeInTheDocument();
  });

  it.each([
    ["the first", 0, 1],
    ["another", 1, 2],
  ])("tells of %s load when it arrives", async (_which, before, after) => {
    let count = before;
    serve(() => [aMerchant("Cerealista Exemplo", count)]);
    const { queryClient } = renderBell();
    await waitFor(() => expect(queryClient.getQueryData(farmExitKeys.recent())).toBeDefined());
    expect(screen.queryByText("Saídas de grão na cerealista.")).not.toBeInTheDocument();

    count = after;
    await act(() => queryClient.invalidateQueries({ queryKey: farmExitKeys.recent() }));

    expect(await screen.findByText("Saídas de grão na cerealista.")).toBeInTheDocument();
  });

  it.each([
    ["in a cerealista", "grain_merchant", "movement:read"],
    ["without the permission to see the movements", "farm", "stock_balance:read"],
  ] as const)("never asks %s", async (_where, kind, permission) => {
    const asked = serve(() => [aMerchant("Cerealista Exemplo", 1)]);
    const { queryClient } = renderBell(kind, restrictedTo(permission));

    await waitFor(() => expect(queryClient.getQueryData(TASK_NOTICE_KEY)).toBeDefined());

    expect(asked).toEqual([]);
  });
});
