import { act, fireEvent, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { toast } from "sonner";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { Toaster } from "@/components/ui/sonner";
import type { CompanyKind } from "@/lib/navigation";
import { GATHER_MS, forgetNoticeSounds } from "@/lib/notice-sound";
import { forgetNoticeTones } from "@/lib/notice-tones";
import { todayInBrasilia } from "@/lib/period";
import type { Membership } from "@/lib/permissions";
import { farmExitKeys, type GrainMerchantExits } from "@/lib/records/farm-exits";
import { TASK_NOTICE_KEY } from "@/lib/records/task-notice";
import { installAudio } from "@/test/audio";
import { aCompany } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { renderInCompany, restrictedTo } from "@/test/render";

import { NoticeBell } from "./notice-bell";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

function aMerchant(name: string, recent_count: number | null, standing_count = recent_count): GrainMerchantExits {
  const status = recent_count === null ? "forbidden" : "ok";
  return { name, status, recent_count, standing_count, more: false, lines: [], totals: [] };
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
    forgetNoticeTones();
    vi.unstubAllGlobals();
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

  it("tells of a load that arrives as another leaves the 7 days, and of none that only leaves", async () => {
    const { tones } = installAudio();
    let merchant = aMerchant("Cerealista Exemplo", 2, 30);
    serve(() => [merchant]);
    const { queryClient } = renderBell();
    const read = async (next: GrainMerchantExits) => {
      merchant = next;
      await act(() => queryClient.invalidateQueries({ queryKey: farmExitKeys.recent() }));
    };
    await waitFor(() => expect(queryClient.getQueryData(farmExitKeys.recent())).toBeDefined());
    fireEvent.click(document.body);

    await read(aMerchant("Cerealista Exemplo", 1, 30));
    await act(() => new Promise((resolve) => setTimeout(resolve, GATHER_MS + 200)));
    expect(tones).toEqual([]);

    await read(aMerchant("Cerealista Exemplo", 1, 31));

    expect(await screen.findByText("Saídas de grão na cerealista.")).toBeInTheDocument();
    await waitFor(() => expect(tones).toEqual(["notice"]));
  });

  it.each<[string, GrainMerchantExits[], GrainMerchantExits[]]>([
    ["the first cerealista linked has only old loads", [], [aMerchant("Cerealista Exemplo", 0, 30)]],
    [
      "one more cerealista is linked and has only old loads",
      [aMerchant("Cerealista Exemplo", 1, 30)],
      [aMerchant("Cerealista Exemplo", 1, 30), aMerchant("Armazém Modelo", 0, 12)],
    ],
    [
      "the person is given access to one more cerealista",
      [aMerchant("Cerealista Exemplo", 1, 30), aMerchant("Armazém Modelo", null)],
      [aMerchant("Cerealista Exemplo", 1, 30), aMerchant("Armazém Modelo", 2, 12)],
    ],
    [
      "an old load is corrected, with no other in the 7 days",
      [aMerchant("Cerealista Exemplo", 0, 30)],
      [aMerchant("Cerealista Exemplo", 1, 30)],
    ],
    [
      "nothing changed in two cerealistas of the same name",
      [aMerchant("Cerealista Exemplo", 1, 5), aMerchant("Cerealista Exemplo", 1, 30)],
      [aMerchant("Cerealista Exemplo", 1, 5), aMerchant("Cerealista Exemplo", 1, 30)],
    ],
  ])("stays silent when %s", async (_what, before, after) => {
    const { tones } = installAudio();
    let merchants = before;
    serve(() => merchants);
    const { queryClient } = renderBell();
    await waitFor(() => expect(queryClient.getQueryData(farmExitKeys.recent())).toBeDefined());
    fireEvent.click(document.body);

    merchants = after;
    await act(() => queryClient.invalidateQueries({ queryKey: farmExitKeys.recent() }));
    await act(() => new Promise((resolve) => setTimeout(resolve, GATHER_MS + 200)));

    expect(tones).toEqual([]);
    expect(screen.queryByText("Saídas de grão na cerealista.")).not.toBeInTheDocument();
  });

  it("speaks once of a new load at one of two cerealistas", async () => {
    const { tones } = installAudio();
    let merchants = [aMerchant("Cerealista Exemplo", 1, 30), aMerchant("Armazém Modelo", 0, 12)];
    serve(() => merchants);
    const { queryClient } = renderBell();
    await waitFor(() => expect(queryClient.getQueryData(farmExitKeys.recent())).toBeDefined());
    fireEvent.click(document.body);

    merchants = [aMerchant("Cerealista Exemplo", 1, 30), aMerchant("Armazém Modelo", 1, 13)];
    await act(() => queryClient.invalidateQueries({ queryKey: farmExitKeys.recent() }));
    await act(() => new Promise((resolve) => setTimeout(resolve, GATHER_MS + 200)));

    await waitFor(() => expect(tones).toEqual(["notice"]));
    expect(screen.getAllByText("Saídas de grão na cerealista.")).toHaveLength(1);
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
