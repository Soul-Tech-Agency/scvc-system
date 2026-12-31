import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { aCompany } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { restrictedTo } from "@/test/render";

import { renderPage } from "../../test/helpers";
import { CONTRACT_ID, STATEMENT_ID, aServiceContract, aStatement } from "../test/factories";
import { apiError, serveServiceContract, serveStatement } from "../test/serve";
import { StatementPage } from "./statement-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

function serveCategory() {
  server.use(
    http.get("/categories/{id}", ({ params, response }) =>
      response(200).json({
        data: {
          id: String(params.id),
          name: "Receita de limpeza",
          kind: "income",
          system_key: null,
          is_payroll: false,
          created_at: "2026-11-01T12:00:00Z",
          deleted_at: null,
        },
      } as never),
    ),
  );
}

describe("StatementPage", () => {
  it("shows what was billed and the receivable", async () => {
    serveServiceContract(aServiceContract());
    serveStatement(aStatement());
    serveCategory();
    renderPage(<StatementPage contractId={CONTRACT_ID} id={STATEMENT_ID} />);
    expect(
      await screen.findByRole("heading", { level: 1, name: "Medição de 24/11/2026 · Contrato de serviço 001/2026 · Prado Cereais" }),
    ).toBeInTheDocument();
    expect(screen.getByText("Confirmada")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Prestação de serviço de Soja em 24/11/2026" })).toHaveAttribute(
      "href",
      "/financeiro/contas-a-receber/01960000-0000-7000-8000-0000000000e6",
    );
    expect(screen.getByText(/Vence em 24\/12\/2026/)).toBeInTheDocument();
    expect(screen.getAllByText("502,00 sc × 4,5 pontos × R$ 1,00").length).toBeGreaterThan(0);
    expect(await screen.findByText("Receita de limpeza")).toBeInTheDocument();
  });

  it("marks the tickets changed after billing", async () => {
    serveServiceContract(
      aServiceContract({
        flagged_tickets: [
          { ticket_id: "01960000-0000-7000-8000-000000000101", scale_code: "48213", statement_id: STATEMENT_ID, code: "ticket_changed_after_billing" },
        ],
      }),
    );
    serveStatement(aStatement());
    serveCategory();
    renderPage(<StatementPage contractId={CONTRACT_ID} id={STATEMENT_ID} />);
    expect(
      await screen.findByText(
        "1 ticket desta medição foi alterado depois dela. Estorne a medição e cobre de novo. Esta medição não muda sozinha.",
      ),
    ).toBeInTheDocument();
    expect(screen.getAllByText("Ticket alterado depois da medição").length).toBeGreaterThan(0);
  });

  it("reverses the statement after the confirmation", async () => {
    const user = userEvent.setup();
    serveServiceContract(aServiceContract());
    serveStatement(aStatement());
    serveCategory();
    let reversed = false;
    server.use(
      http.post("/service-statements/{id}/reverse", ({ response }) => {
        reversed = true;
        return response(200).json({ data: aStatement({ status: "reversed", reversed_at: "2026-11-25T17:05:00Z" }) });
      }),
    );
    const success = vi.spyOn(notify, "success").mockImplementation(() => undefined as never);
    renderPage(<StatementPage contractId={CONTRACT_ID} id={STATEMENT_ID} />);
    await user.click(await screen.findByRole("button", { name: "Estornar medição" }));
    const dialog = await screen.findByRole("alertdialog", { name: /Estornar a medição de 24\/11\/2026, de R\$\s3\.012,00\?/ });
    expect(within(dialog).getByText(/O ticket volta a poder ser cobrado\./)).toBeInTheDocument();
    await user.click(within(dialog).getByRole("button", { name: "Estornar" }));
    await waitFor(() => expect(reversed).toBe(true));
    expect(success).toHaveBeenCalledWith("Medição estornada.");
  });

  it("keeps the dialog open when the receivable has a baixa", async () => {
    const user = userEvent.setup();
    serveServiceContract(aServiceContract());
    serveStatement(aStatement());
    serveCategory();
    server.use(
      http.post("/service-statements/{id}/reverse", ({ response }) =>
        response(422).json(apiError("title_has_settlements", "A conta já tem baixas. Estorne as baixas antes.")),
      ),
    );
    renderPage(<StatementPage contractId={CONTRACT_ID} id={STATEMENT_ID} />);
    await user.click(await screen.findByRole("button", { name: "Estornar medição" }));
    const dialog = await screen.findByRole("alertdialog");
    await user.click(within(dialog).getByRole("button", { name: "Estornar" }));
    expect(await within(dialog).findByText("A conta já tem baixas. Estorne as baixas antes.")).toBeInTheDocument();
    expect(within(dialog).getByRole("link", { name: "Ver a conta a receber" })).toBeInTheDocument();
  });

  it("explains a reversed statement and offers a new one", async () => {
    serveServiceContract(aServiceContract());
    serveStatement(aStatement({ status: "reversed", reversed_at: "2026-11-25T17:05:00Z" }));
    serveCategory();
    renderPage(<StatementPage contractId={CONTRACT_ID} id={STATEMENT_ID} />);
    expect(await screen.findByText(/Esta medição foi estornada em 25\/11\/2026 14:05/)).toBeInTheDocument();
    expect(screen.getByText("Desfeita com o estorno.")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Gerar nova medição" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Estornar medição" })).not.toBeInTheDocument();
  });

  it("sends who can't bill again or reverse a baixa to who can", async () => {
    serveServiceContract(
      aServiceContract({
        flagged_tickets: [
          { ticket_id: "01960000-0000-7000-8000-000000000101", scale_code: "48213", statement_id: STATEMENT_ID, code: "ticket_changed_after_billing" },
        ],
      }),
    );
    serveStatement(aStatement({ title_status: "partial", title_has_settlements: true }));
    serveCategory();
    renderPage(<StatementPage contractId={CONTRACT_ID} id={STATEMENT_ID} />, {
      membership: restrictedTo("service_contract:read", "service_statement:read"),
    });
    expect(
      await screen.findByText(
        "1 ticket desta medição foi alterado depois dela. Peça a quem pode estornar a medição e cobrar de novo. Esta medição não muda sozinha.",
      ),
    ).toBeInTheDocument();
    expect(
      screen.getByText(
        "A conta a receber desta medição já tem baixa. Para estornar a medição, peça a quem pode estornar antes as baixas.",
      ),
    ).toBeInTheDocument();
  });

  it("hides the reverse when the receivable already has a baixa", async () => {
    serveServiceContract(aServiceContract());
    serveStatement(aStatement({ title_status: "partial", title_has_settlements: true }));
    serveCategory();
    renderPage(<StatementPage contractId={CONTRACT_ID} id={STATEMENT_ID} />);
    expect(
      await screen.findByText("A conta a receber desta medição já tem baixa. Para estornar a medição, estorne antes as baixas."),
    ).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Estornar medição" })).not.toBeInTheDocument();
    await userEvent.setup().click(screen.getByRole("button", { name: "Mais ações" }));
    expect(await screen.findByRole("menuitem", { name: /Estornar medição/ })).toHaveAttribute("aria-disabled", "true");
  });

  it("treats a statement of another contract as not found", async () => {
    serveServiceContract(aServiceContract());
    serveStatement(aStatement({ service_contract_id: "other" }));
    renderPage(<StatementPage contractId={CONTRACT_ID} id={STATEMENT_ID} />);
    expect(await screen.findByText("Registro não encontrado")).toBeInTheDocument();
  });

  it("opens with service_statement:read alone, without reading the contract", async () => {
    const contract = serveServiceContract(
      aServiceContract({
        flagged_tickets: [
          { ticket_id: "01960000-0000-7000-8000-000000000101", scale_code: "48213", statement_id: STATEMENT_ID, code: "ticket_changed_after_billing" },
        ],
      }),
    );
    serveStatement(aStatement({ status: "reversed", reversed_at: "2026-11-25T17:05:00Z" }));
    serveCategory();
    renderPage(<StatementPage contractId={CONTRACT_ID} id={STATEMENT_ID} />, {
      membership: restrictedTo("service_statement:read", "service_statement:create"),
    });
    expect(await screen.findByRole("heading", { level: 1, name: "Medição de 24/11/2026" })).toBeInTheDocument();
    expect(screen.getByText(/Esta medição foi estornada em 25\/11\/2026 14:05/)).toBeInTheDocument();
    expect(contract.queries).toHaveLength(0);
    expect(screen.queryByRole("link", { name: /Contrato de serviço 001\/2026/ })).not.toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Contratos de serviço" })).not.toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Gerar nova medição" })).not.toBeInTheDocument();
    expect(screen.queryByText(/desta medição foi alterado depois dela/)).not.toBeInTheDocument();
  });

  it("gives the focus back to Estornar medição after Cancelar or Esc", async () => {
    const user = userEvent.setup();
    serveServiceContract(aServiceContract());
    serveStatement(aStatement());
    serveCategory();
    renderPage(<StatementPage contractId={CONTRACT_ID} id={STATEMENT_ID} />);
    const trigger = await screen.findByRole("button", { name: "Estornar medição" });
    await user.click(trigger);
    await user.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Cancelar" }));
    await waitFor(() => expect(trigger).toHaveFocus());
    await user.click(trigger);
    await screen.findByRole("alertdialog");
    await user.keyboard("{Escape}");
    await waitFor(() => expect(trigger).toHaveFocus());
  });

  it("links a member without service_contract:read back to the list when the statement is not found", async () => {
    serveStatement(aStatement({ service_contract_id: "other" }));
    renderPage(<StatementPage contractId={CONTRACT_ID} id={STATEMENT_ID} />, {
      membership: restrictedTo("service_statement:read"),
    });
    expect(await screen.findByRole("link", { name: "Voltar para contratos de serviço" })).toHaveAttribute(
      "href",
      "/comercial/contratos/servico",
    );
  });

  it("retries only the statement for a member without service_contract:read", async () => {
    const user = userEvent.setup();
    const contract = serveServiceContract(aServiceContract());
    let calls = 0;
    server.use(
      http.get("/service-statements/{id}", ({ response }) => {
        calls += 1;
        return calls === 1
          ? response(500).json(apiError("internal", "Erro interno. Tente novamente.") as never)
          : response(200).json({ data: aStatement() });
      }),
    );
    serveCategory();
    renderPage(<StatementPage contractId={CONTRACT_ID} id={STATEMENT_ID} />, {
      membership: restrictedTo("service_statement:read"),
    });
    await user.click(await screen.findByRole("button", { name: "Tentar de novo" }));
    expect(await screen.findByRole("heading", { level: 1, name: "Medição de 24/11/2026" })).toBeInTheDocument();
    expect(contract.queries).toHaveLength(0);
  });

  it("needs service_statement:read", async () => {
    renderPage(<StatementPage contractId={CONTRACT_ID} id={STATEMENT_ID} />, { membership: restrictedTo("service_contract:read") });
    expect(await screen.findByText("Sem permissão para ver esta página")).toBeInTheDocument();
  });

  it("shows NotAvailableState on a farm", async () => {
    renderPage(<StatementPage contractId={CONTRACT_ID} id={STATEMENT_ID} />, { company: aCompany({ kind: "farm" }) });
    expect(await screen.findByText("Esta área não existe para a sua companhia")).toBeInTheDocument();
  });
});
