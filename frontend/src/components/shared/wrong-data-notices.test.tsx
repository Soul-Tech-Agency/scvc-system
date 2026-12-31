import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import type { components } from "@/lib/api/schema";
import type { Membership } from "@/lib/permissions";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { renderInCompany } from "@/test/render";

import { NoticeBell } from "./notice-bell";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

type ChangeRecord = components["schemas"]["ChangeRecordData"];

const SETTLEMENT = "finance.settlement.remove_wrong_data";
const INTERCOMPANY = "finance.intercompany_payment.remove_wrong_data";
const OWNER: Membership = { role: "owner", permissions: [] };

function aReversal(overrides: Partial<ChangeRecord> = {}, reason: string | null = "Valor com um zero a mais"): ChangeRecord {
  return {
    id: "cr1",
    request_id: null,
    actor_kind: "user",
    actor_id: "u-ana",
    actor_name: "Ana Souza",
    action: SETTLEMENT,
    entity: "settlement",
    entity_id: "st1",
    occurred_at: "2026-12-30T12:00:00Z",
    anonymized_at: null,
    assistant_connection_id: null,
    before: null,
    after: { reversal_reason: reason, wrong_data: true } as unknown as ChangeRecord["after"],
    ...overrides,
  };
}

function serveReversals(records: ChangeRecord[]) {
  const asked: URLSearchParams[] = [];
  server.use(
    http.get("/change-records", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      asked.push(query);
      const data = records.filter((record) => record.action === query.get("action"));
      return response(200).json({ data, meta: { page: 1, per_page: 100, total: data.length } });
    }),
  );
  return asked;
}

function renderBell(membership: Membership = OWNER) {
  return renderInCompany(<NoticeBell kind="grain_merchant" membership={membership} />, { userId: "u-me" });
}

describe("payments reversed for wrong data in the bell", () => {
  beforeEach(() => resetNavigation());

  it("tells an owner who reversed and why, the newest first, never what he did himself", async () => {
    const asked = serveReversals([
      aReversal(),
      aReversal({ id: "cr2", action: INTERCOMPANY, actor_name: null, occurred_at: "2026-12-31T12:00:00Z" }, null),
      aReversal({ id: "cr3", actor_id: "u-me", actor_name: "José Lima" }),
    ]);
    renderBell();

    await userEvent.click(await screen.findByRole("button", { name: "Avisos: 2" }));

    const links = screen.getAllByRole("link", { name: /Pagamento estornado: lançado com dado errado/ });
    expect(links.map((link) => link.getAttribute("href"))).toEqual([
      "/auditoria/alteracoes/cr2",
      "/auditoria/alteracoes/cr1",
    ]);
    expect(screen.getByText("Por Ana Souza em 30/12/2026. Motivo: Valor com um zero a mais")).toBeInTheDocument();
    expect(screen.getByText("Por usuário removido em 31/12/2026")).toBeInTheDocument();
    expect(asked.map((query) => query.get("action")).sort()).toEqual([INTERCOMPANY, SETTLEMENT]);
    const days = (Date.now() - Date.parse(asked[0]?.get("from") ?? "")) / 86_400_000;
    expect(days).toBeCloseTo(7, 1);
  });

  it("says how many it does not show", async () => {
    serveReversals(Array.from({ length: 23 }, (_, index) => aReversal({ id: `cr${index}` })));
    renderBell();

    await userEvent.click(await screen.findByRole("button", { name: "Avisos: 21" }));

    expect(screen.getByRole("link", { name: /E mais 3/ })).toHaveAttribute("href", "/auditoria/alteracoes");
  });

  it("asks for nothing to who is not an owner", async () => {
    const asked = serveReversals([aReversal()]);
    const { queryClient } = renderBell({ role: "restricted", permissions: ["change_record:read", "settlement:delete"] });

    await userEvent.click(screen.getByRole("button", { name: "Avisos" }));

    expect(await screen.findByText("Nenhum aviso.")).toBeInTheDocument();
    await waitFor(() => expect(queryClient.isFetching()).toBe(0));
    expect(asked).toEqual([]);
  });
});
