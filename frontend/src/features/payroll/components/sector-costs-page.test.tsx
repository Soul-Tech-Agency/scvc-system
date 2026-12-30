import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { seriousAxeViolations } from "@/test/axe";
import { errorBody } from "@/test/factories";
import { payrollHttp } from "@/test/payroll/http";
import { renderPayrollPage } from "@/test/payroll/render";
import { server } from "@/test/msw/server";
import { restrictedTo } from "@/test/render";

import type { CostCenter, SectorCosts } from "../api/cost-centers";
import { SECTOR_COSTS_TEXTS, SectorCostsPage } from "./sector-costs-page";
import { SectorsPage } from "./sectors-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });

const ADMIN: CostCenter = {
  id: "c-admin",
  kind: "administrative",
  name: "Administrativo",
  field_id: null,
  system: true,
  version: 1,
  created_at: "2026-10-01T12:00:00Z",
  deleted_at: null,
};
const SILO: CostCenter = { ...ADMIN, id: "c-silo", kind: "silo", name: "Silo 3", system: false };

function costs(hidden: boolean): SectorCosts {
  return {
    data: [
      { cost_center_id: ADMIN.id, name: ADMIN.name, kind: ADMIN.kind, removed: false, amount: 900_000, single_person: false, pending: true },
      { cost_center_id: SILO.id, name: SILO.name, kind: SILO.kind, removed: false, amount: hidden ? null : 300_000, single_person: true, pending: false },
    ],
    meta: { competence: "2026-10-01", total: hidden ? 900_000 : 1_200_000, hidden: hidden ? 1 : 0, estimated: false },
  };
}

function serveCosts(body: SectorCosts) {
  const months: (string | null)[] = [];
  server.use(
    payrollHttp.get("/payroll/reports/cost-centers", ({ request, response }) => {
      months.push(new URL(request.url).searchParams.get("competence"));
      return response(200).json(body);
    }),
  );
  return months;
}

describe("SectorCostsPage", () => {
  beforeEach(() => {
    vi.useFakeTimers({ toFake: ["Date"] });
    vi.setSystemTime(new Date("2026-11-10T15:00:00Z"));
  });
  afterEach(() => vi.useRealTimers());

  it("says a sector of one person has no value for who sees only the totals", async () => {
    const months = serveCosts(costs(true));
    const { container } = renderPayrollPage(<SectorCostsPage />, { membership: restrictedTo("payroll_summary:read") });

    const row = (await screen.findByText("Silo 3")).closest("tr") as HTMLElement;
    expect(within(row).getByText(SECTOR_COSTS_TEXTS.hiddenAmount)).toBeInTheDocument();
    expect(screen.getByText(SECTOR_COSTS_TEXTS.hidden(1))).toBeInTheDocument();
    expect(screen.getByRole("rowheader", { name: SECTOR_COSTS_TEXTS.shownTotal })).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: SECTOR_COSTS_TEXTS.sectors })).not.toBeInTheDocument();
    expect(months).toEqual(["2026-10-01"]);
    expect(await seriousAxeViolations(container)).toEqual([]);
  });

  it("shows every value to who reads the payroll, and marks the one of one person", async () => {
    serveCosts(costs(false));
    renderPayrollPage(<SectorCostsPage />, { membership: restrictedTo("payroll:read") });

    const row = (await screen.findByText("Silo 3")).closest("tr") as HTMLElement;
    expect(row).toHaveTextContent("3.000,00");
    expect(row).toHaveTextContent(SECTOR_COSTS_TEXTS.onePerson);
    expect(screen.getByRole("rowheader", { name: SECTOR_COSTS_TEXTS.total })).toBeInTheDocument();
  });

  it("is refused without either permission", async () => {
    renderPayrollPage(<SectorCostsPage />, { membership: restrictedTo("employee:read") });
    expect(screen.queryByRole("heading", { name: SECTOR_COSTS_TEXTS.title })).not.toBeInTheDocument();
  });
});

describe("SectorsPage", () => {
  it("registers a silo, and Administrativo has no actions", async () => {
    const sent: unknown[] = [];
    server.use(
      payrollHttp.get("/payroll/cost-centers", ({ response }) => response(200).json({ data: [ADMIN] })),
      payrollHttp.post("/payroll/cost-centers", async ({ request, response }) => {
        sent.push(await request.json());
        return response(201).json({ data: SILO });
      }),
    );
    renderPayrollPage(<SectorsPage />);
    const user = userEvent.setup();

    expect(await screen.findByRole("table", { name: "Setores da folha" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Ações do setor Administrativo" })).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Novo setor" }));
    const dialog = await screen.findByRole("dialog", { name: "Novo setor" });
    await user.click(within(dialog).getByRole("combobox", { name: "Tipo" }));
    await user.click(await screen.findByRole("option", { name: "Silo" }));
    await user.type(within(dialog).getByLabelText("Nome"), "Silo 3");
    await user.click(within(dialog).getByRole("button", { name: "Salvar" }));

    await waitFor(() => expect(sent).toEqual([{ kind: "silo", name: "Silo 3" }]));
  });

  it("says why a sector in use is not removed", async () => {
    server.use(
      payrollHttp.get("/payroll/cost-centers", ({ response }) => response(200).json({ data: [ADMIN, SILO] })),
      payrollHttp.delete("/payroll/cost-centers/{id}", ({ response }) =>
        response(422).json(errorBody("cost_center_in_use", "Há funcionários neste centro de custo. Troque o centro deles antes.")),
      ),
    );
    renderPayrollPage(<SectorsPage />);
    const user = userEvent.setup();

    await user.click(await screen.findByRole("button", { name: "Ações do setor Silo 3" }));
    await user.click(await screen.findByRole("menuitem", { name: "Remover" }));
    await user.click(await screen.findByRole("button", { name: "Remover" }));

    expect(await screen.findByText(/Há funcionários neste centro de custo/)).toBeInTheDocument();
  });
});
