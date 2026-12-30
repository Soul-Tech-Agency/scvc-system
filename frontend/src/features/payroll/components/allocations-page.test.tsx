import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { seriousAxeViolations } from "@/test/axe";
import { errorBody } from "@/test/factories";
import { server } from "@/test/msw/server";
import { payrollHttp } from "@/test/payroll/http";
import { renderPayrollPage } from "@/test/payroll/render";
import { restrictedTo } from "@/test/render";

import type { AllocationRow } from "../api/allocations";
import type { CostCenter } from "../api/cost-centers";
import { sumMessage } from "../schemas/allocation-schema";
import { AllocationsPage } from "./allocations-page";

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
const ANA: AllocationRow = {
  employee_id: "e-ana",
  partner_id: "p-ana",
  employee_name: "Ana Souza",
  employee_purged: false,
  source: "fallback",
  pending: true,
  allocation_id: "a-ana",
  default_allocation_id: "a-ana-default",
  lines: [{ cost_center_id: ADMIN.id, share: 10_000 }],
};

function serve() {
  const sent: unknown[] = [];
  server.use(
    payrollHttp.get("/payroll/cost-centers", ({ response }) => response(200).json({ data: [ADMIN, SILO] })),
    payrollHttp.get("/payroll/allocations", ({ response }) => response(200).json({ data: [ANA] })),
    payrollHttp.put("/payroll/allocations/{employee_id}", async ({ request, response }) => {
      sent.push(await request.json());
      return response(201).json({ data: [] });
    }),
  );
  return sent;
}

describe("AllocationsPage", () => {
  beforeEach(() => {
    vi.useFakeTimers({ toFake: ["Date"] });
    vi.setSystemTime(new Date("2026-11-10T15:00:00Z"));
  });
  afterEach(() => vi.useRealTimers());

  it("divides one person between two sectors, only with 100%", async () => {
    const sent = serve();
    const { container } = renderPayrollPage(<AllocationsPage />, { searchParams: "?competencia=2026-10" });
    const user = userEvent.setup();

    expect(await screen.findByText("Administrativo 100,00%")).toBeInTheDocument();
    expect(await seriousAxeViolations(container)).toEqual([]);
    await user.click(screen.getByRole("button", { name: "Mudar o rateio de Ana Souza" }));
    const dialog = await screen.findByRole("dialog", { name: "Rateio de Ana Souza" });
    expect(within(dialog).queryByRole("radio")).not.toBeInTheDocument();
    const first = within(dialog).getByLabelText("Percentual da linha 1");
    await user.clear(first);
    await user.type(first, "60");
    expect(within(dialog).getByText("A soma precisa ser 100%. Faltam 40,00%.")).toBeInTheDocument();
    expect(within(dialog).getByRole("button", { name: "Salvar" })).toBeDisabled();
    await user.click(within(dialog).getByRole("button", { name: "Adicionar setor" }));
    await user.click(within(dialog).getByRole("combobox", { name: "Setor da linha 2" }));
    await user.click(await screen.findByRole("option", { name: "Silo 3" }));
    await user.type(within(dialog).getByLabelText("Percentual da linha 2"), "40");
    await user.click(within(dialog).getByRole("button", { name: "Salvar" }));

    await waitFor(() =>
      expect(sent).toEqual([
        {
          scope: "month",
          valid_from: "2026-10-01",
          expected_allocation_id: "a-ana",
          lines: [
            { cost_center_id: ADMIN.id, share: 6_000 },
            { cost_center_id: SILO.id, share: 4_000 },
          ],
        },
      ]),
    );
  });

  it("offers every month from now on only from the current month", async () => {
    const sent = serve();
    renderPayrollPage(<AllocationsPage />);
    const user = userEvent.setup();
    await user.click(await screen.findByRole("button", { name: "Mudar o rateio de Ana Souza" }));
    await user.click(await screen.findByRole("radio", { name: "Todos os meses a partir de 11/2026" }));
    await user.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() =>
      expect(sent).toMatchObject([{ scope: "default", expected_allocation_id: "a-ana-default" }]),
    );
  });

  it("keeps the dialog open with the reason when someone else changed it", async () => {
    serve();
    const message = "Este rateio mudou depois que você abriu. Abra de novo, confira e salve.";
    server.use(
      payrollHttp.put("/payroll/allocations/{employee_id}", ({ response }) =>
        response(409).json(errorBody("allocation_changed", message)),
      ),
    );
    renderPayrollPage(<AllocationsPage />);
    const user = userEvent.setup();
    await user.click(await screen.findByRole("button", { name: "Mudar o rateio de Ana Souza" }));
    const dialog = await screen.findByRole("dialog", { name: "Rateio de Ana Souza" });
    await user.click(within(dialog).getByRole("button", { name: "Salvar" }));
    expect(await within(dialog).findByText(message)).toBeInTheDocument();
  });

  it("only shows to who can't change it", async () => {
    serve();
    renderPayrollPage(<AllocationsPage />, { membership: restrictedTo("payroll:read") });
    expect(await screen.findByText("Ana Souza")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /Mudar o rateio/ })).not.toBeInTheDocument();
  });
});

describe("sumMessage", () => {
  it("says what is missing or what passed", () => {
    expect(sumMessage(10_000)).toBeNull();
    expect(sumMessage(9_999)).toBe("A soma precisa ser 100%. Faltam 0,01%.");
    expect(sumMessage(10_050)).toBe("A soma precisa ser 100%. Passou 0,50%.");
  });
});
