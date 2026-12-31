import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { toast } from "sonner";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { Toaster } from "@/components/ui/sonner";
import { GATHER_MS, forgetNoticeSounds } from "@/lib/notice-sound";
import type { Membership } from "@/lib/permissions";
import { WAITING_LOADS_KEY } from "@/lib/records/waiting-loads";
import { aCompany } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { renderInCompany } from "@/test/render";

import { NoticeBell } from "./notice-bell";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const OWNER: Membership = { role: "owner", permissions: [] };

function member(...permissions: string[]): Membership {
  return { role: "restricted", permissions };
}

function serveWaiting(read: () => number) {
  const queries: URLSearchParams[] = [];
  server.use(
    http.get("/sales", ({ request, response }) => {
      queries.push(new URL(request.url).searchParams);
      return response(200).json({ data: [], meta: { page: 1, per_page: 1, total: read() } });
    }),
  );
  return queries;
}

function renderBell(membership: Membership, kind: "farm" | "grain_merchant" = "grain_merchant") {
  return renderInCompany(<NoticeBell kind={kind} membership={membership} />, { company: aCompany({ kind }) });
}

describe("the loads that wait for a contract in the bell", () => {
  beforeEach(() => resetNavigation());

  afterEach(() => {
    act(() => void toast.dismiss());
    forgetNoticeSounds();
    vi.useRealTimers();
  });

  it.each([
    ["the owner of a grain merchant", OWNER, "grain_merchant"],
    ["the owner of a farm", OWNER, "farm"],
    ["who divides sales between contracts", member("sale:read", "sale:update", "contract:read"), "grain_merchant"],
  ] as const)("shows one card, with the count and the way to the loads, to %s", async (_who, membership, kind) => {
    const queries = serveWaiting(() => 3);
    renderBell(membership, kind);

    await userEvent.click(await screen.findByRole("button", { name: "Avisos: 1" }));

    const card = screen.getByRole("listitem");
    expect(
      within(card).getByRole("link", {
        name: /^Contratos: ?Cargas para escolher o contrato, 3\. ?O cliente tem contrato aberto\. Escolha para qual a carga vai\.$/,
      }),
    ).toHaveAttribute("href", "/comercial/vendas?escolher_contrato=1&periodo=todos&safra=todas");
    expect(within(card).queryByRole("button")).not.toBeInTheDocument();
    expect(Object.fromEntries(queries[0]!)).toEqual({ awaiting_contract: "true", per_page: "1" });
  });

  it("comes before the other notices of contracts", async () => {
    serveWaiting(() => 1);
    server.use(
      http.get("/contracts/notices", ({ response }) =>
        response(200).json({
          data: [
            {
              contract_id: "01960000-0000-7000-8000-0000000000c4",
              kind: "removed",
              contract_kind: "sale",
              number: "902/2026",
              partner_name: "Empresa B",
              on: "2027-01-10",
            },
          ],
        }),
      ),
    );
    renderBell(OWNER);

    await userEvent.click(await screen.findByRole("button", { name: "Avisos: 2" }));

    const [first, second] = screen.getAllByRole("listitem");
    expect(first).toHaveTextContent("Cargas para escolher o contrato");
    expect(second).toHaveTextContent("Contrato removido");
  });

  it("leaves the bell when the last one gets a contract", async () => {
    let total = 1;
    serveWaiting(() => total);
    const { queryClient } = renderBell(OWNER);
    await screen.findByRole("button", { name: "Avisos: 1" });

    total = 0;
    await act(() => queryClient.invalidateQueries({ queryKey: ["finance", "contracts"] }));

    await waitFor(() => expect(screen.getByRole("button", { name: "Avisos" })).toBeInTheDocument());
  });

  it("tells of each new load, also where others wait, and not of the ones that leave", async () => {
    vi.useFakeTimers({ toFake: ["Date"] });
    let total = 2;
    serveWaiting(() => total);
    const { queryClient } = renderInCompany(
      <>
        <NoticeBell kind="grain_merchant" membership={OWNER} />
        <Toaster customAriaLabel="Notificações" />
      </>,
    );
    await waitFor(() => expect(queryClient.getQueryData(WAITING_LOADS_KEY)).toBeDefined());
    const read = (next: number) => {
      total = next;
      vi.setSystemTime(Date.now() + 60_000);
      return act(async () => {
        await queryClient.invalidateQueries({ queryKey: WAITING_LOADS_KEY });
        await new Promise((resolve) => setTimeout(resolve, GATHER_MS + 200));
      });
    };

    await read(1);
    expect(screen.queryByText("Cargas para escolher o contrato.")).not.toBeInTheDocument();

    await read(2);
    expect(screen.getAllByText("Cargas para escolher o contrato.")).toHaveLength(1);
  });

  it.each([
    ["the sales", member("sale:update", "contract:read")],
    ["the change of a sale", member("sale:read", "contract:read")],
    ["the contracts", member("sale:read", "sale:update")],
  ])("asks for nothing and shows nothing to who has no permission for %s", async (_what, membership) => {
    const queries = serveWaiting(() => 3);
    renderBell(membership);

    await userEvent.click(screen.getByRole("button", { name: "Avisos" }));

    expect(await screen.findByText("Nenhum aviso.")).toBeInTheDocument();
    expect(queries).toHaveLength(0);
  });
});
