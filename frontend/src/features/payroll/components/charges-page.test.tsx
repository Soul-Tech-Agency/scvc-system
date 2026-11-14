import { screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { seriousAxeViolations } from "@/test/axe";
import { setViewportWidth } from "@/test/match-media";
import { aRunSummary } from "@/test/payroll/factories";
import { aCharges, anError, serveCharges } from "@/test/payroll/handlers";
import { renderPayrollPage } from "@/test/payroll/render";
import { restrictedTo } from "@/test/render";

import { ChargesPage } from "./charges-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 90_000 });

const FIXED =
  "As guias (DARF e FGTS) serão registradas aqui numa próxima atualização. Por enquanto os encargos mostram o valor estimado pelo perfil do empregador.";
const october = aRunSummary({ id: "run-oct", competence: "2026-10-01" });

beforeEach(() => {
  vi.useFakeTimers({ toFake: ["Date"], now: new Date("2026-11-14T13:00:00Z") });
});

afterEach(() => {
  vi.useRealTimers();
});

describe("ChargesPage", () => {
  it("shows the estimate per group with 'Sem guia', the fixed line and the withholdings, read-only", async () => {
    const served = serveCharges(aCharges(), { runs: [october] });
    const { container } = renderPayrollPage(<ChargesPage />);

    const table = await screen.findByRole("table", { name: "Encargos estimados e guias de 10/2026" });
    expect(served.competences[0]).toBe("2026-10-01");
    expect(screen.getByText(FIXED)).toBeInTheDocument();
    expect(await screen.findByRole("link", { name: "folha Mensal de 10/2026" })).toHaveAttribute("href", "/folha/run-oct");
    expect(screen.getByRole("link", { name: "perfil do empregador de 01/2026" })).toHaveAttribute("href", "/folha/configuracoes");

    const fgts = within(table).getByRole("row", { name: /FGTS/ });
    expect(fgts).toHaveTextContent("R$ 1.087,14");
    expect(within(fgts).getByText("Sem guia")).toBeInTheDocument();
    expect(within(fgts).getByText("Estimativa")).toBeInTheDocument();
    expect(within(fgts).getAllByText("sem guia")).toHaveLength(2);
    expect(within(table).getAllByRole("row")).toHaveLength(3);

    const withholdings = screen.getByRole("table", { name: "Retenções dos funcionários em 10/2026" });
    // N1: the table scrolls in its own named, focusable region (axe scrollable-region-focusable).
    expect(withholdings.parentElement).toBe(screen.getByRole("region", { name: "Retenções dos funcionários em 10/2026" }));
    expect(withholdings.parentElement).toHaveAttribute("tabindex", "0");
    expect(within(withholdings).getByRole("row", { name: /INSS descontado/ })).toHaveTextContent("R$ 1.384,49");
    expect(within(withholdings).getByRole("row", { name: /IRRF retido/ })).toHaveTextContent("R$ 340,00");
    expect(screen.getByText("Valores descontados dos funcionários na folha. Não são custo do empregador.")).toBeInTheDocument();

    expect(screen.queryByRole("heading", { name: "Guias do mês" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /Registrar guia/ })).not.toBeInTheDocument();
    expect(await seriousAxeViolations(container)).toEqual([]);
  });

  it("expands Previdência into its components and FGTS into the employees", async () => {
    serveCharges(aCharges(), { runs: [october] });
    renderPayrollPage(<ChargesPage />);

    const table = await screen.findByRole("table", { name: "Encargos estimados e guias de 10/2026" });
    const social = within(table).getByRole("button", { name: "Mostrar detalhes de Previdência" });
    expect(social).toHaveAttribute("aria-expanded", "false");
    await userEvent.click(social);
    expect(social).toHaveAttribute("aria-expanded", "true");
    expect(within(table).getByRole("rowheader", { name: "Terceiros" }).closest("tr")).toHaveTextContent("R$ 366,91");
    expect(within(table).getByRole("rowheader", { name: "INSS patronal" })).toBeInTheDocument();

    await userEvent.click(within(table).getByRole("button", { name: "Mostrar detalhes de FGTS" }));
    const employees = screen.getByRole("table", { name: "FGTS por funcionário" });
    expect(within(employees).getByText("Ana Souza")).toBeInTheDocument();
    expect(within(employees).getByText("Funcionário removido")).toBeInTheDocument();
  });

  it("draws a guide created another way read-only, with its divergence, due date and the link to the payable", async () => {
    serveCharges(
      aCharges({
        social_security: {
          ...aCharges().social_security,
          estimated: 36_691,
          actual: 40_000,
          difference: 3_309,
          status: "divergent",
          cost_basis: "guide",
        },
        guides: [
          {
            guide: {
              id: "g1",
              competence: "2026-10-01",
              guide_kind: "dctfweb_darf",
              period: "monthly",
              version: 1,
              titles: [{ title_id: "t1", role: "personnel" }],
              lines: [],
              created_at: "2026-11-05T12:00:00Z",
            },
            titles: [{ title_id: "t1", total: 40_000, removed_in_finance: false, due_on: "2026-11-20" }],
            consistency: [],
            no_breakdown: true,
          },
        ],
      }),
      { runs: [october] },
    );
    const { container } = renderPayrollPage(<ChargesPage />, { membership: restrictedTo("payroll:read", "title:read") });

    expect(
      await screen.findByText("A guia de Previdência está R$ 33,09 acima do estimado. Os relatórios usam o valor da guia."),
    ).toBeInTheDocument();
    const table = screen.getByRole("table", { name: "Encargos estimados e guias de 10/2026" });
    const social = within(table).getByRole("row", { name: /Previdência/ });
    expect(within(social).getByText("Diverge")).toBeInTheDocument();
    expect(within(social).getByText("Guia")).toBeInTheDocument();
    expect(social).toHaveTextContent("+R$ 33,09 a mais");

    expect(screen.getByRole("heading", { name: "Guias do mês" })).toBeInTheDocument();
    expect(screen.getByText("DARF DCTFWeb 10/2026")).toBeInTheDocument();
    expect(screen.getByText("20/11/2026")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ver conta da guia DARF DCTFWeb 10/2026" })).toHaveAttribute(
      "href",
      "/financeiro/contas-a-pagar/t1",
    );
    expect(screen.getByText("Guia sem discriminação por código de receita.")).toBeInTheDocument();
    expect(screen.getByText(FIXED)).toBeInTheDocument();
    expect(await seriousAxeViolations(container)).toEqual([]);
  });

  it("works without the profile date, warns without a profile and without a run", async () => {
    serveCharges(aCharges({ profile_missing: true, profile_valid_from: undefined }), { runs: [] });
    renderPayrollPage(<ChargesPage />);

    expect(
      await screen.findByText("Não há perfil do empregador para 10/2026. Sem ele os encargos não são estimados."),
    ).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Abrir perfil do empregador" })).toHaveAttribute("href", "/folha/configuracoes");
    expect(
      await screen.findByText("Não há folha registrada em 10/2026. Registre a folha para estimar os encargos."),
    ).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Registrar folha" })).toHaveAttribute("href", "/folha/nova?competencia=2026-10");
    expect(screen.queryByText(/Estimativa pela/)).not.toBeInTheDocument();
  });

  it("names only the profile in the header line when the month has no run", async () => {
    serveCharges(aCharges(), { runs: [] });
    renderPayrollPage(<ChargesPage />);
    expect(await screen.findByText("Não há folha registrada em 10/2026. Registre a folha para estimar os encargos.")).toBeInTheDocument();
    expect(screen.getByText(/^Estimativa pelo/).textContent).toBe("Estimativa pelo perfil do empregador de 01/2026.");
  });

  it("opens for payroll_summary:read without the runs read or the FGTS per employee", async () => {
    const served = serveCharges(aCharges({ fgts_by_employee: null }), { runs: [october] });
    renderPayrollPage(<ChargesPage />, { membership: restrictedTo("payroll_summary:read"), searchParams: "?competencia=2026-09" });

    const table = await screen.findByRole("table", { name: "Encargos estimados e guias de 09/2026" });
    expect(served.competences[0]).toBe("2026-09-01");
    expect(within(table).queryByRole("button", { name: "Mostrar detalhes de FGTS" })).not.toBeInTheDocument();
    expect(screen.getByText(/Estimativa pelas folhas de 09\/2026/)).toBeInTheDocument();
    expect(screen.getByText(/perfil do empregador de 01\/2026/)).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: /perfil do empregador/ })).not.toBeInTheDocument();
  });

  it("shows the Previdência do 13º with its own withholdings", async () => {
    const security = aCharges().social_security;
    serveCharges(aCharges({ social_security_thirteenth: security }), { runs: [october] });
    renderPayrollPage(<ChargesPage />);
    expect(await screen.findByRole("rowheader", { name: /Previdência do 13º/ })).toBeInTheDocument();
    expect(screen.getByRole("heading", { name: "Retenções dos funcionários do 13º" })).toBeInTheDocument();
    expect(screen.getByRole("table", { name: "Retenções dos funcionários em 10/2026" })).toBeInTheDocument();
    expect(screen.getByRole("table", { name: "Retenções dos funcionários do 13º em 10/2026" })).toBeInTheDocument();
  });

  it("shows the error and the forbidden state", async () => {
    serveCharges(aCharges(), { failure: { status: 500, body: anError("internal", "Erro interno.") } });
    const { unmount } = renderPayrollPage(<ChargesPage />);
    expect(await screen.findByText("Não foi possível carregar os encargos.")).toBeInTheDocument();
    unmount();

    renderPayrollPage(<ChargesPage />, { membership: restrictedTo("employee:read") });
    expect(await screen.findByText("Sem permissão para ver esta página")).toBeInTheDocument();
  });

  it("draws blocks at 360 px, with nothing in a wide table", async () => {
    setViewportWidth(360);
    serveCharges(aCharges(), { runs: [october] });
    const { container } = renderPayrollPage(<ChargesPage />);

    const blocks = await screen.findByRole("list", { name: "Encargos de 10/2026" });
    expect(screen.getByRole("heading", { level: 2, name: "Encargos de 10/2026" })).toBeInTheDocument();
    expect(screen.queryByRole("table", { name: "Encargos estimados e guias de 10/2026" })).not.toBeInTheDocument();
    expect(screen.queryByRole("table", { name: "Retenções dos funcionários em 10/2026" })).not.toBeInTheDocument();
    const social = within(blocks).getByRole("heading", { name: /Previdência/ }).closest("li") as HTMLElement;
    expect(within(social).getByText("Custo usado")).toBeInTheDocument();
    expect(within(social).getByText("Estimativa")).toBeInTheDocument();
    expect(within(social).getByText("Sem guia")).toBeInTheDocument();
    expect(within(social).getByText("Componentes")).toBeInTheDocument();
    const fgts = within(blocks).getByRole("heading", { name: "FGTS" }).closest("li") as HTMLElement;
    expect(within(fgts).getByText("Funcionário removido")).toBeInTheDocument();
    expect(screen.getByRole("heading", { name: "INSS descontado" })).toBeInTheDocument();
    expect(await seriousAxeViolations(container)).toEqual([]);
  });
});
