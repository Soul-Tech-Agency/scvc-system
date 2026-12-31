import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { aCompany } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { restrictedTo } from "@/test/render";

import { renderPage } from "../../test/helpers";
import { anAttachment } from "../../test/signed-copies";
import {
  CONTRACT_ID,
  STATEMENT_ID,
  aLink,
  aServiceContract,
  aStatement,
  aTicket,
} from "../test/factories";
import { apiError, serveLinks, serveServiceContract, serveShortfallCharges, serveStatements } from "../test/serve";
import { ServiceContractPage, closedNotice } from "./service-contract-page";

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
  serveShortfallCharges([]);
}

describe("ServiceContractPage", () => {
  it("opens with a period until 31/12/9999 and leaves out the waiver's end date", async () => {
    setup({
      delivery_until: "9999-12-31",
      waiver_balance: { measured_quantity: 0, waived_quantity: 0, remaining_quantity: 0, until: "+10000-01-30" },
    });
    renderPage(<ServiceContractPage id={CONTRACT_ID} />);

    expect(await screen.findByRole("heading", { name: "Isenção da taxa de secagem e limpeza" })).toBeInTheDocument();
    expect(screen.getByText(/até as sacas medidas neste contrato\. O que passar paga a taxa\.$/)).toBeInTheDocument();
    expect(screen.queryByText("Isenção vale até")).not.toBeInTheDocument();
  });

  it("shows the contract, its figures, the linked tickets and the statements", async () => {
    setup();
    renderPage(<ServiceContractPage id={CONTRACT_ID} />);

    expect(await screen.findByRole("heading", { level: 1, name: "Contrato de serviço 001/2026 · Prado Cereais" })).toBeInTheDocument();
    expect(screen.getByText("Limpeza · R$ 1,50 por saca")).toBeInTheDocument();
    expect(screen.getByText("Secagem · R$ 1,00 por saca por ponto acima de 14%")).toBeInTheDocument();
    expect(screen.getByText("Cada medição é cobrada 30 dias depois dela.")).toBeInTheDocument();
    expect(screen.getByRole("heading", { name: "Isenção da taxa de secagem e limpeza" })).toBeInTheDocument();
    expect(screen.queryByText("Mudar a isenção")).not.toBeInTheDocument();
    expect(screen.getByText("24% da estimativa")).toBeInTheDocument();
    expect(await screen.findByRole("heading", { name: "Tickets vinculados (4)" })).toBeInTheDocument();
    expect(screen.getAllByText("Ticket alterado depois da medição").length).toBeGreaterThan(0);
    expect(screen.getAllByText("Há mais de um desconto marcado como umidade.").length).toBeGreaterThan(0);
    expect(screen.getAllByText("A umidade está fora de 0 a 100%.").length).toBeGreaterThan(0);
    expect(screen.getAllByText("Não cobrável").length).toBeGreaterThan(0);
    expect(screen.getAllByText("Ticket removido").length).toBeGreaterThan(0);
    expect(await screen.findByRole("heading", { name: "Medições (2)" })).toBeInTheDocument();
    expect(screen.getAllByText("Estornada").length).toBeGreaterThan(0);
    expect(screen.getAllByText("Desfeita com o estorno.").length).toBeGreaterThan(0);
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
    expect(screen.getByText("Estorne a medição e cobre de novo. A medição já feita não muda sozinha.")).toBeInTheDocument();
    expect(screen.getByText("Ticket 48213")).toBeInTheDocument();
    expect(screen.getByText("Só os primeiros 1.000 tickets cobrados foram conferidos.")).toBeInTheDocument();
  });

  it("sends who can't bill again or reverse a baixa to who can", async () => {
    setup({
      flagged_tickets: [{ ticket_id: BILLED_TICKET.id, scale_code: "48213", statement_id: STATEMENT_ID, code: "ticket_changed_after_billing" }],
    });
    serveStatements([aStatement({ title_status: "partial", title_has_settlements: true })]);
    renderPage(<ServiceContractPage id={CONTRACT_ID} />, {
      membership: restrictedTo("service_contract:read", "service_statement:read", "service_statement:delete"),
    });
    const billAgain = "Peça a quem pode estornar a medição e cobrar de novo.";
    expect(await screen.findByText(`${billAgain} A medição já feita não muda sozinha.`)).toBeInTheDocument();
    expect((await screen.findAllByTitle(billAgain)).length).toBeGreaterThan(0);
    await userEvent.click(await screen.findByRole("button", { name: "Ações da medição de 24/11/2026" }));
    expect(await screen.findByRole("menuitem", { name: /^Estornar/ })).toHaveAccessibleDescription(
      "A conta a receber desta medição já tem baixa. Para estornar a medição, peça a quem pode estornar antes as baixas.",
    );
  });

  it("explains a closed contract and offers to reopen it", async () => {
    setup({ status: "closed", closed_at: "2026-11-20T15:00:00Z" });
    renderPage(<ServiceContractPage id={CONTRACT_ID} />);
    expect(await screen.findByText(/Este contrato foi encerrado em 20\/11\/2026/)).toBeInTheDocument();
    expect(closedNotice("2027-01-01T01:30:00Z")).toContain("encerrado em 31/12/2026.");
    expect(screen.getByRole("button", { name: "Reabrir contrato" })).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Editar" })).not.toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Gerar medição" })).not.toBeInTheDocument();
  });

  it("leaves to the owner the reopening, and says so", async () => {
    setup({ status: "closed", closed_at: "2026-11-20T15:00:00Z" });
    renderPage(<ServiceContractPage id={CONTRACT_ID} />, {
      membership: restrictedTo("service_contract:read", "service_contract:update", "change_record:read"),
    });
    expect(await screen.findByText(/Para cobrar de novo, o dono precisa reabrir o contrato\.$/)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Reabrir contrato" })).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Mais ações" }));
    expect(await screen.findByRole("menuitem", { name: "Ver histórico" })).toBeInTheDocument();
    expect(screen.queryByRole("menuitem", { name: "Reabrir contrato" })).not.toBeInTheDocument();
  });

  it("leaves to the owner the removal of a closed contract's signed copy", async () => {
    setup({ status: "closed", closed_at: "2026-12-01T12:00:00Z", signed: true, attachments: [anAttachment()] });
    renderPage(<ServiceContractPage id={CONTRACT_ID} />, {
      membership: restrictedTo("service_contract:read", "service_contract:update"),
    });
    expect(await screen.findByText("Contrato encerrado: só o dono remove uma via assinada.")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Ações da via contrato-004-2026-1.pdf" }));
    expect(await screen.findByRole("menuitem", { name: "Baixar" })).toBeInTheDocument();
    expect(screen.queryByRole("menuitem", { name: "Remover" })).not.toBeInTheDocument();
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
        return response(200).json({ data: { shortfall_charge: null } });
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
    await waitFor(() => expect(document.getElementById("tickets")).toHaveFocus());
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
