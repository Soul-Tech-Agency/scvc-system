import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { aCompany } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { restrictedTo } from "@/test/render";

import { renderPage } from "../../test/helpers";
import {
  CONTRACT_ID,
  STATEMENT_ID,
  aLink,
  aServiceContract,
  aStatement,
  aTicket,
} from "../test/factories";
import { apiError, serveLinks, serveServiceContract, serveStatements } from "../test/serve";
import { ServiceContractPage } from "./service-contract-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const BILLED_TICKET = aTicket();
const AMBIGUOUS_TICKET = aTicket({
  id: "01960000-0000-7000-8000-000000000102",
  scale_code: "48240",
  moisture_values: ["16.0", "2.0"],
});
const OUT_OF_RANGE_TICKET = aTicket({
  id: "01960000-0000-7000-8000-000000000103",
  scale_code: "48271",
  moisture_values: ["104.0"],
});

function setup(overrides: Parameters<typeof aServiceContract>[0] = {}) {
  serveServiceContract(aServiceContract(overrides));
  serveLinks([
    aLink({ ticket: BILLED_TICKET, statement_id: STATEMENT_ID, changed_after_billing: true }),
    aLink({ ticket: AMBIGUOUS_TICKET }),
    aLink({ ticket: OUT_OF_RANGE_TICKET }),
    aLink({ ticket: null, ticket_id: "01960000-0000-7000-8000-000000000109" }),
  ]);
  serveStatements([aStatement(), aStatement({ id: "s2", status: "reversed", reversed_at: "2026-11-25T17:05:00Z" })]);
}

describe("ServiceContractPage", () => {
  it("shows the contract, its figures, the linked tickets and the statements", async () => {
    setup();
    renderPage(<ServiceContractPage id={CONTRACT_ID} />);

    expect(await screen.findByRole("heading", { level: 1, name: "Contrato de serviço 001/2026 · Porto Cereais" })).toBeInTheDocument();
    expect(screen.getByText("Limpeza · R$ 1,50 por saca")).toBeInTheDocument();
    expect(screen.getByText("Secagem · R$ 1,00 por saca por ponto acima de 14%")).toBeInTheDocument();
    expect(screen.getByText("Cada medição é cobrada 30 dias depois dela.")).toBeInTheDocument();
    expect(screen.getByText("Isenta: retiradas de Soja de 01/11/2026 a 31/12/2026")).toBeInTheDocument();
    expect(screen.getByText("24% da estimativa")).toBeInTheDocument();
    expect(await screen.findByRole("heading", { name: "Tickets vinculados (4)" })).toBeInTheDocument();
    expect(screen.getAllByText("Ticket alterado depois da medição").length).toBeGreaterThan(0);
    expect(screen.getAllByText("Há mais de um desconto marcado como umidade.").length).toBeGreaterThan(0);
    expect(screen.getAllByText("A umidade está fora de 0 a 100%.").length).toBeGreaterThan(0);
    expect(screen.getAllByText("Não cobrável").length).toBeGreaterThan(0);
    expect(screen.getAllByText("Ticket removido").length).toBeGreaterThan(0);
    expect(await screen.findByRole("heading", { name: "Medições (2)" })).toBeInTheDocument();
    expect(screen.getAllByText("Estornada").length).toBeGreaterThan(0);
    expect(screen.getAllByText("Removida.").length).toBeGreaterThan(0);
    expect(screen.getAllByText("vence 24/12/2026").length).toBeGreaterThan(0);
    expect(screen.getAllByRole("link", { name: "Gerar medição" })[0]).toHaveAttribute(
      "href",
      `/comercial/contratos/servico/${CONTRACT_ID}/medicoes/nova`,
    );
  });

  it("warns about the tickets changed after billing", async () => {
    setup({
      flagged_tickets: [{ ticket_id: BILLED_TICKET.id, scale_code: "48213", statement_id: STATEMENT_ID, code: "ticket_changed_after_billing" }],
      flagged_truncated: true,
    });
    renderPage(<ServiceContractPage id={CONTRACT_ID} />);
    expect(await screen.findByText("1 ticket alterado depois da medição")).toBeInTheDocument();
    expect(screen.getByText("Ticket 48213")).toBeInTheDocument();
    expect(screen.getByText("Só os primeiros 1.000 tickets cobrados foram conferidos.")).toBeInTheDocument();
  });

  it("explains a closed contract and offers to reopen it", async () => {
    setup({ status: "closed", closed_at: "2026-11-20T15:00:00Z" });
    renderPage(<ServiceContractPage id={CONTRACT_ID} />);
    expect(await screen.findByText(/Este contrato foi encerrado em 20\/11\/2026/)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Reabrir contrato" })).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Editar" })).not.toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Gerar medição" })).not.toBeInTheDocument();
  });

  it("disables Remover while there are tickets or statements", async () => {
    const user = userEvent.setup();
    setup();
    renderPage(<ServiceContractPage id={CONTRACT_ID} />);
    await screen.findByRole("heading", { name: "Tickets vinculados (4)" });
    await user.click(screen.getByRole("button", { name: "Mais ações" }));
    const remove = await screen.findByRole("menuitem", { name: /Remover/ });
    expect(remove).toHaveAttribute("aria-disabled", "true");
    expect(within(remove).getByText("Tem tickets ou medições.")).toBeInTheDocument();
  });

  it("unlinks a ticket after the confirmation", async () => {
    const user = userEvent.setup();
    setup();
    const success = vi.spyOn(notify, "success").mockImplementation(() => undefined as never);
    const removed: string[] = [];
    server.use(
      http.delete("/service-contracts/{id}/tickets/{ticket_id}", ({ params, response }) => {
        removed.push(String(params.ticket_id));
        return response(204).empty();
      }),
    );
    renderPage(<ServiceContractPage id={CONTRACT_ID} />);
    const [menu] = await screen.findAllByRole("button", { name: "Ações do ticket 48240" });
    await user.click(menu as HTMLElement);
    await user.click(await screen.findByRole("menuitem", { name: "Desvincular" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Desvincular o ticket 48240?" });
    await user.click(within(dialog).getByRole("button", { name: "Desvincular" }));
    await waitFor(() => expect(removed).toEqual([AMBIGUOUS_TICKET.id]));
    expect(success).toHaveBeenCalledWith("Ticket desvinculado.");
  });

  it("changes the waiver with the version", async () => {
    const user = userEvent.setup();
    setup();
    const bodies: unknown[] = [];
    server.use(
      http.patch("/service-contracts/{id}", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(200).json({ data: aServiceContract({ waives_withdrawal_fee: false, waives_withdrawal_fee_until: null }) });
      }),
    );
    renderPage(<ServiceContractPage id={CONTRACT_ID} />);
    await user.click(await screen.findByRole("button", { name: "Mudar a isenção" }));
    const dialog = await screen.findByRole("dialog", { name: "Mudar a isenção da taxa de retirada" });
    await user.click(within(dialog).getByRole("checkbox", { name: "Isenta taxa de retirada" }));
    await user.click(within(dialog).getByRole("button", { name: "Salvar" }));
    await waitFor(() =>
      expect(bodies).toEqual([{ version: 3, waives_withdrawal_fee: false, waives_withdrawal_fee_until: null }]),
    );
  });

  it("puts a number in use under the field", async () => {
    const user = userEvent.setup();
    setup();
    const message = "Já existe um contrato de serviço com o número 002/2026.";
    server.use(
      http.patch("/service-contracts/{id}", ({ response }) =>
        response(409).json(apiError("service_contract_number_in_use", message)),
      ),
    );
    renderPage(<ServiceContractPage id={CONTRACT_ID} />);
    await user.click(await screen.findByRole("button", { name: "Mudar o número" }));
    const dialog = await screen.findByRole("dialog", { name: "Mudar o número do contrato" });
    const input = within(dialog).getByRole("textbox", { name: /Número do contrato/ });
    await user.clear(input);
    await user.type(input, "002/2026");
    await user.click(within(dialog).getByRole("button", { name: "Salvar número" }));
    expect(await within(dialog).findByText(message)).toBeInTheDocument();
  });

  it("hides the statements without service_statement:read", async () => {
    setup();
    renderPage(<ServiceContractPage id={CONTRACT_ID} />, { membership: restrictedTo("service_contract:read") });
    expect(await screen.findByText("Você não tem permissão para ver as medições.")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Mudar o número" })).not.toBeInTheDocument();
  });

  it("shows the not-found state", async () => {
    setup({ id: "other" });
    renderPage(<ServiceContractPage id={CONTRACT_ID} />);
    expect(await screen.findByText("Registro não encontrado")).toBeInTheDocument();
  });

  it("shows NotAvailableState on a farm", async () => {
    setup();
    renderPage(<ServiceContractPage id={CONTRACT_ID} />, { company: aCompany({ kind: "farm" }) });
    expect(await screen.findByText("Esta área não existe para a sua companhia")).toBeInTheDocument();
  });
});
