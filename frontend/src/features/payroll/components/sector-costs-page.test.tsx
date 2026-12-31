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

const COSTS: SectorCosts = {
  data: [
    { cost_center_id: ADMIN.id, name: ADMIN.name, kind: ADMIN.kind, removed: false, amount: 900_000, single_person: false, pending: true },
    { cost_center_id: SILO.id, name: SILO.name, kind: SILO.kind, removed: false, amount: 300_000, single_person: true, pending: false },
  ],
  meta: { competence: "2026-10-01", total: 1_200_000, estimated: false },
};

function serveCosts() {
  const months: (string | null)[] = [];
  server.use(
    payrollHttp.get("/payroll/reports/cost-centers", ({ request, response }) => {
      months.push(new URL(request.url).searchParams.get("competence"));
      return response(200).json(COSTS);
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

  it("shows every value to who reads the payroll, and marks the one of one person", async () => {
    const months = serveCosts();
    const { container } = renderPayrollPage(<SectorCostsPage />, { membership: restrictedTo("payroll:read") });

    const row = (await screen.findByText("Silo 3")).closest("tr") as HTMLElement;
    expect(row).toHaveTextContent("3.000,00");
    expect(row).toHaveTextContent(SECTOR_COSTS_TEXTS.onePerson);
    expect(screen.getByRole("rowheader", { name: SECTOR_COSTS_TEXTS.total })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: SECTOR_COSTS_TEXTS.sectors })).toBeInTheDocument();
    expect(months).toEqual(["2026-10-01"]);
    expect(await seriousAxeViolations(container)).toEqual([]);
  });

  it("is refused to who sees only the totals, and never calls the API", async () => {
    const months = serveCosts();
    renderPayrollPage(<SectorCostsPage />, { membership: restrictedTo("payroll_summary:read") });

    expect(await screen.findByText("Sem permissão para ver esta página")).toBeInTheDocument();
    expect(screen.queryByRole("heading", { name: SECTOR_COSTS_TEXTS.title })).not.toBeInTheDocument();
    expect(months).toEqual([]);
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
