import { screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import type { components } from "@/lib/api/schema";
import type { CompanyKind } from "@/lib/navigation";
import type { Membership } from "@/lib/permissions";
import { aCompany } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { renderInCompany, restrictedTo } from "@/test/render";

import { NoticeBell } from "./notice-bell";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const PURCHASE_ID = "01960000-0000-7000-8000-0000000000c1";

function aNotice(
  overrides: Partial<components["schemas"]["WithholdingNoticeData"]> = {},
): components["schemas"]["WithholdingNoticeData"] {
  return {
    id: "01960000-0000-7000-8000-0000000000d1",
    kind: "month_moved",
    purchase_id: PURCHASE_ID,
    producer_id: null,
    producer_name: null,
    tax_name: "Funrural",
    reason: null,
    previous_rate: null,
    rate: null,
    previous_month: "2026-09",
    month: "2026-10",
    changed_by_name: null,
    occurred_at: "2026-10-05T12:00:00Z",
    ...overrides,
  };
}

function serveNotices(data: components["schemas"]["WithholdingNoticeData"][]) {
  let calls = 0;
  server.use(
    http.get("/withholding-notices", ({ response }) => {
      calls += 1;
      return response(200).json({ data });
    }),
  );
  return () => calls;
}

function renderBell(membership: Membership, kind: CompanyKind = "grain_merchant") {
  return renderInCompany(<NoticeBell kind={kind} membership={membership} />, { company: aCompany({ kind }) });
}

describe("withholding changes in the bell", () => {
  beforeEach(() => resetNavigation());

  it("tells an owner the tax taken off, the rate changed and the month moved", async () => {
    serveNotices([
      aNotice({
        id: "01960000-0000-7000-8000-0000000000d2",
        kind: "tax_removed",
        reason: "Produtor isento por liminar",
        changed_by_name: "Ana",
        previous_month: null,
        month: null,
      }),
      aNotice({
        id: "01960000-0000-7000-8000-0000000000d3",
        kind: "rate_changed",
        purchase_id: null,
        reason: "Nova lei do Funrural",
        previous_rate: "1.50",
        rate: "1.63",
        previous_month: null,
        month: null,
      }),
      aNotice(),
    ]);
    renderBell({ role: "owner", permissions: [] });

    await userEvent.click(await screen.findByRole("button", { name: "Avisos: 3" }));

    expect(screen.getByRole("link", { name: /Imposto tirado de uma compra/ })).toHaveAttribute(
      "href",
      `/comercial/compras/${PURCHASE_ID}`,
    );
    expect(
      screen.getByText("Funrural, por Ana em 05/10/2026. Motivo: Produtor isento por liminar"),
    ).toBeInTheDocument();
    expect(screen.getByRole("link", { name: /Percentual de imposto mudou/ })).toHaveAttribute(
      "href",
      "/financeiro/impostos-retidos/impostos",
    );
    expect(
      screen.getByText("Funrural: de 1,50% para 1,63% em 05/10/2026. Motivo: Nova lei do Funrural"),
    ).toBeInTheDocument();
    expect(
      screen.getByText("Funrural: de 09/2026 para 10/2026, pela nota da compra, em 05/10/2026."),
    ).toBeInTheDocument();
  });

  it("tells an owner the tax and the producer that stopped being withheld", async () => {
    const stopped = { purchase_id: null, previous_month: null, month: null, changed_by_name: "Ana" };
    serveNotices([
      aNotice({
        ...stopped,
        id: "01960000-0000-7000-8000-0000000000d4",
        kind: "tax_stopped",
        reason: "Lei nova dispensou",
      }),
      aNotice({
        ...stopped,
        id: "01960000-0000-7000-8000-0000000000d5",
        kind: "producer_stopped",
        producer_id: "p1",
        producer_name: "Pedro",
        reason: "Paga na folha de pagamento",
      }),
    ]);
    renderBell({ role: "owner", permissions: [] });

    await userEvent.click(await screen.findByRole("button", { name: "Avisos: 2" }));

    expect(screen.getByRole("link", { name: /Imposto deixou de ser retido/ })).toHaveAttribute(
      "href",
      "/financeiro/impostos-retidos/impostos",
    );
    expect(screen.getByText("Funrural, por Ana em 05/10/2026. Motivo: Lei nova dispensou")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: /Produtor ficou sem o imposto/ })).toHaveAttribute(
      "href",
      "/parceiros/p1/impostos-retidos",
    );
    expect(
      screen.getByText("Funrural, de Pedro, por Ana em 05/10/2026. Motivo: Paga na folha de pagamento"),
    ).toBeInTheDocument();
  });

  it("leads who cannot open the purchase to the payables", async () => {
    serveNotices([aNotice()]);
    renderBell(restrictedTo("title:read"));

    await userEvent.click(await screen.findByRole("button", { name: "Avisos: 1" }));

    expect(screen.getByRole("link", { name: /Retenção mudou de mês/ })).toHaveAttribute(
      "href",
      "/financeiro/contas-a-pagar",
    );
  });

  it.each([
    ["the taxes", restrictedTo("title:read"), "/financeiro/contas-a-pagar"],
    ["the partners", restrictedTo("title:read", "withholding_tax:read"), "/financeiro/impostos-retidos/impostos"],
  ])("leads who cannot see %s to a page that opens", async (_, membership, taxes) => {
    serveNotices([
      aNotice({ id: "n1", kind: "rate_changed", purchase_id: null, previous_rate: "1.50", rate: "1.63", reason: "Lei nova" }),
      aNotice({ id: "n2", kind: "tax_stopped", purchase_id: null, reason: "Lei nova" }),
      aNotice({ id: "n3", kind: "producer_stopped", purchase_id: null, producer_id: "p1", producer_name: "Pedro", reason: "Folha" }),
    ]);
    renderBell(membership);

    await userEvent.click(await screen.findByRole("button", { name: "Avisos: 3" }));

    expect(screen.getByRole("link", { name: /Percentual de imposto mudou/ })).toHaveAttribute("href", taxes);
    expect(screen.getByRole("link", { name: /Imposto deixou de ser retido/ })).toHaveAttribute("href", taxes);
    expect(screen.getByRole("link", { name: /Produtor ficou sem o imposto/ })).toHaveAttribute(
      "href",
      "/financeiro/contas-a-pagar",
    );
  });

  it.each<[string, Membership, CompanyKind]>([
    ["who does not read the payables", restrictedTo("purchase:read"), "grain_merchant"],
    ["a farm, which withholds nothing", restrictedTo("title:read"), "farm"],
  ])("asks for nothing to %s", async (_, membership, kind) => {
    const calls = serveNotices([aNotice()]);
    renderBell(membership, kind);

    await userEvent.click(screen.getByRole("button", { name: "Avisos" }));

    expect(await screen.findByText("Nenhum aviso.")).toBeInTheDocument();
    expect(calls()).toBe(0);
  });
});
