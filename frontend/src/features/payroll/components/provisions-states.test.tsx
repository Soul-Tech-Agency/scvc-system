import { screen, waitFor, within } from "@testing-library/react";
import { NuqsTestingAdapter } from "nuqs/adapters/testing";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { seriousAxeViolations } from "@/test/axe";
import { setViewportWidth } from "@/test/match-media";
import { aChargeProfile, aRunSummary } from "@/test/payroll/factories";
import { anError, serveChargeProfiles, serveRuns } from "@/test/payroll/handlers";
import { aProvisionBalance, amounts, serveProvisions } from "@/test/payroll/provisions";
import { renderPayrollPage } from "@/test/payroll/render";
import { createTestQueryClient, renderInCompany, restrictedTo } from "@/test/render";

import { ProvisionsPage } from "./provisions-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 90_000 });

const ana = aProvisionBalance();
const maria = aProvisionBalance({
  employee_id: "01960000-0000-7000-8000-0000000e0003",
  employee_name: "Maria Souza",
  balance: amounts(-10_000, -2_000, 60_000, 10_000),
});
const pedro = aProvisionBalance({
  employee_id: "01960000-0000-7000-8000-0000000e0004",
  employee_name: "Pedro Alves",
  month: amounts(0, 0, 0, 0),
  balance: amounts(0, 0, 0, 0),
});

function names(): string[] {
  const table = screen.getByRole("table", { name: /Saldo das provisões/ });
  const body = table.querySelector("tbody");
  return body
    ? within(body)
        .getAllByRole("row")
        .map((row) => within(row).getAllByRole("cell")[0]?.textContent ?? "")
    : [];
}

beforeEach(() => {
  vi.useFakeTimers({ toFake: ["Date"], now: new Date("2026-11-14T13:00:00Z") });
  setViewportWidth(1280);
  serveChargeProfiles([aChargeProfile({ confirmed: true })]);
  serveRuns([aRunSummary({ competence: "2026-10-01" })]);
});

afterEach(() => {
  vi.useRealTimers();
});

describe("ProvisionsPage states and filters", () => {
  it("opens on the last competência with a monthly run and moves with the arrows", async () => {
    const runs = serveRuns([aRunSummary({ competence: "2026-09-01" })]);
    const served = serveProvisions([ana]);
    renderPayrollPage(<ProvisionsPage />);

    expect(await screen.findByRole("table", { name: "Saldo das provisões em 09/2026" })).toBeInTheDocument();
    expect(runs.queries[0].get("run_type")).toBe("monthly");
    expect(served.queries[0].get("competence")).toBe("2026-09-01");
    expect(screen.getByText("Saldo no fim de 09/2026 · perfil de encargos de 01/2026")).toBeInTheDocument();
    expect(screen.queryByText("Confirmar com o contador")).not.toBeInTheDocument();

    await userEvent.click(screen.getByRole("button", { name: "Próxima competência" }));
    expect(await screen.findByRole("table", { name: "Saldo das provisões em 10/2026" })).toBeInTheDocument();
    expect(served.queries.at(-1)?.get("competence")).toBe("2026-10-01");
  });

  it("shows only balances by default, then all, the negative ones, and a search by name", async () => {
    serveProvisions([ana, maria, pedro]);
    renderPayrollPage(<ProvisionsPage />, { searchParams: "?competencia=2026-10" });

    await screen.findByRole("table", { name: "Saldo das provisões em 10/2026" });
    expect(names()).toEqual(["Ana Souza", "Maria Souza"]);

    await userEvent.click(screen.getByRole("combobox", { name: "Mostrar" }));
    await userEvent.click(await screen.findByRole("option", { name: "Todos" }));
    expect(names()).toEqual(["Ana Souza", "Maria Souza", "Pedro Alves"]);

    await userEvent.click(screen.getByRole("combobox", { name: "Mostrar" }));
    await userEvent.click(await screen.findByRole("option", { name: "Saldo negativo" }));
    expect(names()).toEqual(["Maria Souza"]);

    await userEvent.click(screen.getByRole("combobox", { name: "Mostrar" }));
    await userEvent.click(await screen.findByRole("option", { name: "Com saldo" }));
    await userEvent.type(screen.getByRole("textbox", { name: "Buscar funcionário" }), "ana");
    expect(await screen.findByRole("button", { name: "Ver extrato de Ana Souza" })).toBeInTheDocument();
    expect(names()).toEqual(["Ana Souza"]);
  });

  it("keeps an employee whose parts cancel out but one is negative under 'Com saldo'", async () => {
    const early = aProvisionBalance({
      employee_id: "01960000-0000-7000-8000-0000000e0005",
      employee_name: "Bruno Dias",
      balance: amounts(-10_000, 0, 10_000, 0),
    });
    serveProvisions([early, pedro]);
    renderPayrollPage(<ProvisionsPage />, { searchParams: "?competencia=2026-10" });

    await screen.findByRole("table", { name: "Saldo das provisões em 10/2026" });
    expect(names()).toEqual(["Bruno Dias"]);
    expect(screen.getByText("Saldo negativo")).toBeInTheDocument();
  });

  it("marks the previous competência's numbers as busy until the new ones arrive", async () => {
    serveProvisions([ana]);
    renderPayrollPage(<ProvisionsPage />, { searchParams: "?competencia=2026-10" });
    await screen.findByRole("table", { name: "Saldo das provisões em 10/2026" });
    expect(screen.getByRole("table").closest("[aria-busy='true']")).toBeNull();

    let release = () => {};
    serveProvisions([maria], { gate: new Promise<void>((resolve) => {
      release = resolve;
    }) });
    await userEvent.click(screen.getByRole("button", { name: "Próxima competência" }));
    await waitFor(() => expect(screen.getByRole("table").closest("[aria-busy='true']")).not.toBeNull());
    expect(names()).toEqual(["Ana Souza"]);

    release();
    await waitFor(() => expect(names()).toEqual(["Maria Souza"]));
    expect(screen.getByRole("table").closest("[aria-busy='true']")).toBeNull();
  });

  it("reads the provisions again when the page mounts, even within the stale time", async () => {
    const queryClient = createTestQueryClient();
    queryClient.setDefaultOptions({ queries: { retry: false, gcTime: Infinity, staleTime: 30_000 } });
    const page = (
      <NuqsTestingAdapter searchParams="?competencia=2026-10">
        <ProvisionsPage />
      </NuqsTestingAdapter>
    );
    serveProvisions([ana]);
    const { unmount } = renderInCompany(page, { queryClient });
    expect(await screen.findByRole("button", { name: "Ver extrato de Ana Souza" })).toBeInTheDocument();
    unmount();

    serveProvisions([maria]);
    renderInCompany(page, { queryClient });
    expect(await screen.findByRole("button", { name: "Ver extrato de Maria Souza" })).toBeInTheDocument();
  });

  it("notes carried balances when the competência has no live Mensal run, even with other runs", async () => {
    serveRuns([
      aRunSummary({ id: "01960000-0000-7000-8000-00000000f101", competence: "2026-10-01", run_type: "vacation" }),
      aRunSummary({ id: "01960000-0000-7000-8000-00000000f102", competence: "2026-10-01", void: true }),
    ]);
    serveProvisions([ana]);
    const { container } = renderPayrollPage(<ProvisionsPage />, { searchParams: "?competencia=2026-10" });

    const note = await screen.findByText(
      "Ainda não há folha mensal de 10/2026. Os saldos são os do fim do último mês com folha; nada foi provisionado em 10/2026.",
    );
    expect(note.closest("[role='status']")).not.toBeNull();
    expect(screen.getByRole("link", { name: "Registrar folha" })).toHaveAttribute("href", "/folha/nova?competencia=2026-10");
    expect(screen.getByRole("table", { name: "Saldo das provisões em 10/2026" })).toBeInTheDocument();
    expect(await seriousAxeViolations(container)).toEqual([]);
  });

  it("notes carried balances without the link to a reader", async () => {
    serveRuns([]);
    serveProvisions([ana]);
    renderPayrollPage(<ProvisionsPage />, {
      searchParams: "?competencia=2026-10",
      membership: restrictedTo("payroll:read"),
    });

    expect(await screen.findByText(/^Ainda não há folha mensal de 10\/2026/)).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Registrar folha" })).not.toBeInTheDocument();
  });

  it("adds no note when the Mensal run exists or the runs cannot be read", async () => {
    serveProvisions([ana]);
    const { unmount } = renderPayrollPage(<ProvisionsPage />, { searchParams: "?competencia=2026-10" });
    await screen.findByRole("table", { name: "Saldo das provisões em 10/2026" });
    expect(screen.queryByText(/Ainda não há folha mensal/)).not.toBeInTheDocument();
    unmount();

    serveRuns([], { failure: { status: 500, body: anError("internal", "Erro interno.") } });
    renderPayrollPage(<ProvisionsPage />, { searchParams: "?competencia=2026-10" });
    await screen.findByRole("table", { name: "Saldo das provisões em 10/2026" });
    await waitFor(() => expect(screen.queryByText(/Ainda não há folha mensal/)).not.toBeInTheDocument());
    expect(screen.queryByRole("button", { name: "Tentar de novo" })).not.toBeInTheDocument();
  });

  it("says nothing was found for a search with no match and clears it", async () => {
    serveProvisions([ana]);
    renderPayrollPage(<ProvisionsPage />, { searchParams: "?competencia=2026-10&busca=zz" });

    expect(await screen.findByText("Nada encontrado")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Limpar filtros" }));
    expect(await screen.findByRole("table", { name: "Saldo das provisões em 10/2026" })).toBeInTheDocument();
  });

  it("explains an empty competência and offers to record the run to who can create", async () => {
    serveProvisions([]);
    const { container } = renderPayrollPage(<ProvisionsPage />, { searchParams: "?competencia=2026-10" });

    expect(await screen.findByRole("heading", { name: "Nenhuma provisão até 10/2026" })).toBeInTheDocument();
    expect(screen.getByText("As provisões nascem da folha mensal. Registre a folha para ver os saldos.")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Registrar folha" })).toHaveAttribute("href", "/folha/nova?competencia=2026-10");
    expect(await seriousAxeViolations(container)).toEqual([]);
  });

  it("does not offer to record the run to a reader", async () => {
    serveProvisions([]);
    renderPayrollPage(<ProvisionsPage />, {
      searchParams: "?competencia=2026-10",
      membership: restrictedTo("payroll:read"),
    });

    expect(await screen.findByRole("heading", { name: "Nenhuma provisão até 10/2026" })).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Registrar folha" })).not.toBeInTheDocument();
  });

  it("shows the error with a retry", async () => {
    serveProvisions([], { failure: { status: 500, body: anError("internal", "Erro interno.") } });
    renderPayrollPage(<ProvisionsPage />, { searchParams: "?competencia=2026-10" });

    expect(await screen.findByRole("button", { name: "Tentar de novo" })).toBeInTheDocument();
    serveProvisions([ana]);
    await userEvent.click(screen.getByRole("button", { name: "Tentar de novo" }));
    expect(await screen.findByRole("table", { name: "Saldo das provisões em 10/2026" })).toBeInTheDocument();
  });

  it("shows no permission without Folha and when the API refuses", async () => {
    serveProvisions([ana]);
    const { unmount } = renderPayrollPage(<ProvisionsPage />, {
      searchParams: "?competencia=2026-10",
      membership: restrictedTo("partner:read"),
    });
    expect(await screen.findByRole("heading", { name: "Sem permissão para ver esta página" })).toBeInTheDocument();
    unmount();

    serveProvisions([], { failure: { status: 403, body: anError("forbidden", "Sem permissão.") } });
    renderPayrollPage(<ProvisionsPage />, {
      searchParams: "?competencia=2026-10",
      membership: restrictedTo("payroll:read"),
    });
    expect(await screen.findByRole("heading", { name: "Sem permissão para ver esta página" })).toBeInTheDocument();
  });

  it("reads a missing name as a removed employee, listed last", async () => {
    serveProvisions([aProvisionBalance({ employee_id: "01960000-0000-7000-8000-0000000e0009", employee_name: null }), maria]);
    renderPayrollPage(<ProvisionsPage />, { searchParams: "?competencia=2026-10" });

    expect(await screen.findByRole("button", { name: "Ver extrato de Funcionário removido" })).toBeInTheDocument();
    expect(names()).toEqual(["Maria Souza", "Funcionário removido Este funcionário foi removido do cadastro."]);
    expect(screen.queryByText("Nome indisponível")).not.toBeInTheDocument();
  });

  it("marks an employee terminated by the end of the competência, not one in notice", async () => {
    serveProvisions([
      aProvisionBalance({ terminated_on: "2026-10-31" }),
      aProvisionBalance({ employee_id: "01960000-0000-7000-8000-0000000e0003", employee_name: "Maria Souza", terminated_on: "2026-11-05" }),
      aProvisionBalance({ employee_id: "01960000-0000-7000-8000-0000000e0006", employee_name: "Pedro Alves", terminated_on: "2026-09-15" }),
    ]);
    const { container } = renderPayrollPage(<ProvisionsPage />, { searchParams: "?competencia=2026-10" });

    await screen.findByRole("table", { name: "Saldo das provisões em 10/2026" });
    expect(names()).toEqual(["Ana Souza, Desligado", "Maria Souza", "Pedro Alves, Desligado"]);
    expect(screen.getByRole("button", { name: "Ver extrato de Ana Souza" })).toBeInTheDocument();
    expect(await seriousAxeViolations(container)).toEqual([]);

    await userEvent.click(screen.getByRole("button", { name: "Próxima competência" }));
    await screen.findByRole("table", { name: "Saldo das provisões em 11/2026" });
    expect(names()).toEqual(["Ana Souza, Desligado", "Maria Souza, Desligado", "Pedro Alves, Desligado"]);
  });

  it("lists the employees as blocks at 360 px", async () => {
    setViewportWidth(360);
    serveProvisions([{ ...ana, terminated_on: "2026-10-31" }, maria]);
    const { container } = renderPayrollPage(<ProvisionsPage />, { searchParams: "?competencia=2026-10" });

    const list = await screen.findByRole("list", { name: "Saldo das provisões em 10/2026" });
    const items = within(list).getAllByRole("listitem");
    expect(items).toHaveLength(2);
    expect(within(items[1]).getByText("Saldo negativo")).toBeInTheDocument();
    expect(within(items[0]).getByRole("button", { name: "Ver extrato de Ana Souza" })).toBeInTheDocument();
    expect(within(items[0]).getByText(/Desligado/)).toBeInTheDocument();
    expect(screen.queryByRole("table")).not.toBeInTheDocument();
    expect(await seriousAxeViolations(container)).toEqual([]);
  });
});
