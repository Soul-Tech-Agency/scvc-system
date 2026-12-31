import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { restrictedTo } from "@/test/render";

import { renderPage } from "../../test/helpers";
import {
  CATEGORY_ID,
  CONTRACT_ID,
  STATEMENT_ID,
  aLink,
  aPreview,
  aServiceContract,
  aStatement,
  aTicket,
  anItem,
} from "../test/factories";
import {
  apiError,
  serveLinks,
  servePreview,
  serveServiceContract,
  serveServiceContracts,
  serveStatement,
  serveStatements,
  serveSuggestions,
} from "../test/serve";
import { ServiceContractPage } from "./service-contract-page";
import { ServiceContractsPage } from "./service-contracts-page";
import { StatementFormPage } from "./statement-form-page";
import { StatementPage } from "./statement-page";
import { TicketSuggestionsPage } from "./ticket-suggestions-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const FIRST = "01960000-0000-7000-8000-000000000101";
const SECOND = "01960000-0000-7000-8000-000000000102";

const CATEGORY = {
  id: CATEGORY_ID,
  name: "Receita de limpeza",
  kind: "income",
  system_key: null,
  is_payroll: false,
  created_at: "2026-11-01T12:00:00Z",
  deleted_at: null,
};

function serveCategories() {
  server.use(
    http.get("/categories", ({ response }) =>
      response(200).json({ data: [CATEGORY], meta: { page: 1, per_page: 100, total: 1 } } as never),
    ),
    http.get("/categories/{id}", ({ response }) => response(200).json({ data: CATEGORY } as never)),
  );
}

function twoTicketItems() {
  return [anItem(), anItem({ ticket_id: SECOND, scale_code: "48240", value: 71_000 })];
}

async function previewOnce(user: ReturnType<typeof userEvent.setup>) {
  await user.click(await screen.findByRole("button", { name: "Calcular prévia" }));
  await screen.findByRole("heading", { name: /Prévia/ });
}

describe("Gerar medição (QA)", () => {
  it("names the refused ticket by its code when the confirmation answers 422", async () => {
    const user = userEvent.setup();
    serveServiceContract(aServiceContract({ lines: [{ service_type: "cleaning", pricing: "per_sack", price: 150, base_moisture: null }] }));
    serveLinks([aLink()]);
    serveCategories();
    servePreview(aPreview({ items: [anItem()], total: 75_300 }));
    server.use(
      http.post("/service-statements", ({ response }) =>
        response(422).json(
          apiError(
            "ticket_billed",
            "Este ticket já foi cobrado em uma medição. Para desvinculá-lo ou cobrá-lo de novo, estorne a medição.",
            { ticket_id: FIRST },
          ) as never,
        ),
      ),
    );
    renderPage(<StatementFormPage contractId={CONTRACT_ID} />);
    await previewOnce(user);
    await user.click(await screen.findByRole("button", { name: "Confirmar medição" }));
    expect(
      await screen.findByText(
        "O ticket 48213: Este ticket já foi cobrado em uma medição. Para desvinculá-lo ou cobrá-lo de novo, estorne a medição. Confira as medições do contrato e refaça a prévia.",
      ),
    ).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Refazer a prévia" })).toBeInTheDocument();
  });

  it("says a zero total creates no receivable", async () => {
    const user = userEvent.setup();
    serveServiceContract(aServiceContract());
    serveLinks([aLink()]);
    serveCategories();
    servePreview(aPreview({ items: [anItem({ value: 0 })], total: 0 }));
    renderPage(<StatementFormPage contractId={CONTRACT_ID} />);
    await previewOnce(user);
    expect(await screen.findByText("O total é R$ 0,00. A medição é registrada e não cria conta a receber.")).toBeInTheDocument();
    expect(screen.getByText("Com total de R$ 0,00 não é criada conta a receber.")).toBeInTheDocument();
  });

  it("warns that a period with more than 500 tickets was cut", async () => {
    const user = userEvent.setup();
    serveServiceContract(aServiceContract());
    serveLinks([aLink()]);
    serveCategories();
    servePreview(aPreview({ truncated: true }));
    renderPage(<StatementFormPage contractId={CONTRACT_ID} />);
    await previewOnce(user);
    expect(
      await screen.findByText(
        "A medição pega no máximo 500 tickets por vez, pela data de pesagem. Há mais tickets neste período: confirme esta e gere outra medição para o resto.",
      ),
    ).toBeInTheDocument();
  });

  it("explains a ticket whose moisture cannot be read and keeps it out", async () => {
    const user = userEvent.setup();
    serveServiceContract(aServiceContract());
    serveLinks([aLink()]);
    serveCategories();
    servePreview(
      aPreview({
        flagged: [{ ticket_id: SECOND, code: "ticket_moisture_ambiguous", scale_code: "48240", second_weighing_at: "2026-11-14T18:02:00Z" }],
      }),
    );
    renderPage(<StatementFormPage contractId={CONTRACT_ID} />);
    await previewOnce(user);
    const out = await screen.findByRole("heading", { name: "Ficaram de fora (1)" });
    const section = out.closest("section") ?? document.body;
    expect(within(section as HTMLElement).getByText("Não cobrável")).toBeInTheDocument();
    expect(
      within(section as HTMLElement).getByText(
        "Não foi possível ler a umidade deste ticket: há mais de um desconto marcado como umidade ou o valor está fora de 0 a 100%. Corrija na balança para cobrar a secagem.",
      ),
    ).toBeInTheDocument();
  });

  it("shows nothing to bill and keeps the confirmation disabled", async () => {
    const user = userEvent.setup();
    serveServiceContract(aServiceContract());
    serveLinks([aLink()]);
    serveCategories();
    servePreview(
      aPreview({
        billable_ticket_ids: [],
        items: [],
        total: 0,
        flagged: [{ ticket_id: FIRST, code: "ticket_billed", scale_code: "48213", second_weighing_at: "2026-11-12T12:41:00Z" }],
      }),
    );
    renderPage(<StatementFormPage contractId={CONTRACT_ID} />);
    await user.click(await screen.findByRole("button", { name: "Calcular prévia" }));
    expect(await screen.findByText("Nenhum ticket para cobrar")).toBeInTheDocument();
    expect(screen.getByText("Já cobrado")).toBeInTheDocument();
    expect(screen.getByText("Este ticket já foi cobrado em uma medição.")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Confirmar medição" })).toBeDisabled();
  });

  it("uses the plural chip after taking two tickets out", async () => {
    const user = userEvent.setup();
    const THIRD = "01960000-0000-7000-8000-000000000103";
    serveServiceContract(aServiceContract());
    serveLinks([aLink()]);
    serveCategories();
    const previews = servePreview(() =>
      aPreview({
        billable_ticket_ids: [FIRST, SECOND, THIRD],
        items: [anItem(), anItem({ ticket_id: SECOND, scale_code: "48240" }), anItem({ ticket_id: THIRD, scale_code: "48271" })],
      }),
    );
    renderPage(<StatementFormPage contractId={CONTRACT_ID} />);
    await previewOnce(user);
    const [second] = screen.getAllByRole("button", { name: "Tirar o ticket 48240 da medição" });
    await user.click(second as HTMLElement);
    await waitFor(() => expect(previews.bodies).toHaveLength(2));
    const [third] = await screen.findAllByRole("button", { name: "Tirar o ticket 48271 da medição" });
    await user.click(third as HTMLElement);
    await waitFor(() => expect(previews.bodies).toHaveLength(3));
    expect(await screen.findByText("Você tirou 2 tickets desta medição")).toBeInTheDocument();
  });
});

describe("Uma medição (QA)", () => {
  it("uses the plural in the estorno text for two tickets", async () => {
    const user = userEvent.setup();
    serveServiceContract(aServiceContract());
    serveStatement(aStatement({ items: twoTicketItems(), total: 146_300, title_amount: 146_300 }));
    serveCategories();
    renderPage(<StatementPage contractId={CONTRACT_ID} id={STATEMENT_ID} />);
    await user.click(await screen.findByRole("button", { name: "Estornar medição" }));
    const dialog = await screen.findByRole("alertdialog");
    expect(
      within(dialog).getByText(
        "A conta a receber de R$ 1.463,00 e a medição ficam no histórico como Estornadas. Os 2 tickets voltam a poder ser cobrados. Esta ação não pode ser desfeita.",
      ),
    ).toBeInTheDocument();
  });

  it("warns in the estorno that a closed contract must be reopened to bill again", async () => {
    const user = userEvent.setup();
    serveServiceContract(aServiceContract({ status: "closed", closed_at: "2026-11-28T12:00:00Z" }));
    serveStatement(aStatement());
    serveCategories();
    renderPage(<StatementPage contractId={CONTRACT_ID} id={STATEMENT_ID} />);
    await user.click(await screen.findByRole("button", { name: "Estornar medição" }));
    const dialog = await screen.findByRole("alertdialog");
    expect(
      within(dialog).getByText(/O contrato está encerrado\. Para cobrar estes tickets de novo, será preciso reabri-lo\./),
    ).toBeInTheDocument();
  });

  it("explains a conflict in the estorno and keeps the dialog open", async () => {
    const user = userEvent.setup();
    serveServiceContract(aServiceContract());
    serveStatement(aStatement());
    serveCategories();
    server.use(
      http.post("/service-statements/{id}/reverse", ({ response }) =>
        response(409).json(apiError("conflict", "Este contrato de serviço foi alterado por outra pessoa.") as never),
      ),
    );
    renderPage(<StatementPage contractId={CONTRACT_ID} id={STATEMENT_ID} />);
    await user.click(await screen.findByRole("button", { name: "Estornar medição" }));
    const dialog = await screen.findByRole("alertdialog");
    await user.click(within(dialog).getByRole("button", { name: "Estornar" }));
    expect(
      await within(dialog).findByText(
        "A conta a receber desta medição mudou enquanto você estornava. Nada foi estornado. Atualize e tente de novo.",
      ),
    ).toBeInTheDocument();
    expect(within(dialog).getByRole("button", { name: "Atualizar" })).toBeInTheDocument();
  });

  it("tells a zero total has no receivable", async () => {
    serveServiceContract(aServiceContract());
    serveStatement(
      aStatement({
        total: 0,
        title_id: null,
        title_amount: null,
        title_description: null,
        title_status: null,
        title_next_due_on: null,
        title_has_settlements: null,
        title_installments_count: null,
        title_overdue: null,
      }),
    );
    serveCategories();
    renderPage(<StatementPage contractId={CONTRACT_ID} id={STATEMENT_ID} />);
    expect(await screen.findByText("Não há conta a receber: o total é R$ 0,00.")).toBeInTheDocument();
  });

  it("gives the focus back to Reabrir contrato after Cancelar", async () => {
    const user = userEvent.setup();
    serveServiceContract(aServiceContract({ status: "closed", closed_at: "2026-11-28T12:00:00Z" }));
    serveStatement(aStatement({ status: "reversed", reversed_at: "2026-11-29T12:00:00Z" }));
    serveCategories();
    renderPage(<StatementPage contractId={CONTRACT_ID} id={STATEMENT_ID} />);
    const trigger = await screen.findByRole("button", { name: "Reabrir contrato" });
    await user.click(trigger);
    await user.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Cancelar" }));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    await waitFor(() => expect(trigger).toHaveFocus());
  });

  it("leaves the reopening to the owner on a reversed medição of a closed contract", async () => {
    serveServiceContract(aServiceContract({ status: "closed", closed_at: "2026-11-28T12:00:00Z" }));
    serveStatement(aStatement({ status: "reversed", reversed_at: "2026-11-29T12:00:00Z" }));
    serveCategories();
    renderPage(<StatementPage contractId={CONTRACT_ID} id={STATEMENT_ID} />, {
      membership: restrictedTo("service_statement:read", "service_contract:read", "service_contract:update"),
    });
    expect(
      await screen.findByText("O contrato está encerrado: para cobrar de novo, o dono precisa reabrir o contrato."),
    ).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Reabrir contrato" })).not.toBeInTheDocument();
  });

  it("counts one ticket in the singular in the header", async () => {
    serveServiceContract(aServiceContract());
    serveStatement(aStatement());
    serveCategories();
    renderPage(<StatementPage contractId={CONTRACT_ID} id={STATEMENT_ID} />);
    await screen.findByRole("heading", { level: 1, name: /Medição de 24\/11\/2026/ });
    expect(screen.queryByText(/^1 tickets ·/)).not.toBeInTheDocument();
    expect(screen.getByText(/^1 ticket ·/)).toBeInTheDocument();
  });
});

describe("Um contrato de serviço (QA)", () => {
  it("closes the reopen dialog and says it is already open on service_contract_open", async () => {
    const user = userEvent.setup();
    serveServiceContract(aServiceContract({ status: "closed", closed_at: "2026-11-28T12:00:00Z" }));
    serveLinks([]);
    serveStatements([]);
    const failure = vi.spyOn(notify, "error").mockImplementation(() => undefined as never);
    const info = vi.spyOn(notify, "info").mockImplementation(() => undefined as never);
    server.use(
      http.post("/service-contracts/{id}/reopen", ({ response }) =>
        response(422).json(apiError("service_contract_open", "Este contrato de serviço já está aberto.") as never),
      ),
    );
    renderPage(<ServiceContractPage id={CONTRACT_ID} />);
    const [reopen] = await screen.findAllByRole("button", { name: "Reabrir contrato" });
    await user.click(reopen as HTMLElement);
    const dialog = await screen.findByRole("alertdialog", { name: "Reabrir o contrato de serviço 001/2026 com Prado Cereais?" });
    await user.type(within(dialog).getByRole("textbox", { name: /Motivo da reabertura/ }), "Encerrado por engano.");
    await user.click(within(dialog).getByRole("button", { name: "Reabrir contrato" }));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    const shown = [...failure.mock.calls, ...info.mock.calls].map((call) => call[0]);
    expect(shown).toContain("Este contrato de serviço já está aberto.");
  });

  it("says when the check of changed tickets stopped early", async () => {
    serveServiceContract(aServiceContract({ flagged_truncated: true }));
    serveLinks([aLink()]);
    serveStatements([]);
    renderPage(<ServiceContractPage id={CONTRACT_ID} />);
    expect(await screen.findByText("Só os primeiros 1.000 tickets cobrados foram conferidos.")).toBeInTheDocument();
  });

  it("offers Sugerir tickets as the primary and disables Gerar medição while nothing is linked", async () => {
    serveServiceContract(aServiceContract());
    serveLinks([]);
    serveStatements([]);
    renderPage(<ServiceContractPage id={CONTRACT_ID} />);
    expect(await screen.findByText("Nenhum ticket vinculado")).toBeInTheDocument();
    expect(await screen.findByText("Nenhuma medição")).toBeInTheDocument();
    expect(screen.getByText("Vincule tickets primeiro.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /Gerar medição/ })).toBeDisabled();
  });

  it("keeps the unlink dialog open with the API's message when the ticket was billed", async () => {
    const user = userEvent.setup();
    const ticket = aTicket({ id: SECOND, scale_code: "48240" });
    serveServiceContract(aServiceContract());
    serveLinks([aLink({ ticket })]);
    serveStatements([]);
    server.use(
      http.delete("/service-contracts/{id}/tickets/{ticket_id}", ({ response }) =>
        response(422).json(
          apiError("ticket_billed", "Este ticket já foi cobrado em uma medição. Para desvinculá-lo ou cobrá-lo de novo, estorne a medição.", {
            ticket_id: SECOND,
          }) as never,
        ),
      ),
    );
    renderPage(<ServiceContractPage id={CONTRACT_ID} />);
    const [menu] = await screen.findAllByRole("button", { name: "Ações do ticket 48240" });
    await user.click(menu as HTMLElement);
    await user.click(await screen.findByRole("menuitem", { name: "Desvincular" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Desvincular o ticket 48240?" });
    await user.click(within(dialog).getByRole("button", { name: "Desvincular" }));
    expect(
      await within(dialog).findByText(
        "Este ticket já foi cobrado em uma medição. Para desvinculá-lo ou cobrá-lo de novo, estorne a medição.",
      ),
    ).toBeInTheDocument();
    await user.click(within(dialog).getByRole("button", { name: "Cancelar" }));
    await waitFor(() => expect(document.getElementById("tickets")).toHaveFocus());
  });
});

describe("Sugerir tickets (QA)", () => {
  it("asks before discarding a selection", async () => {
    const user = userEvent.setup();
    serveServiceContract(aServiceContract());
    serveSuggestions([{ data: [aTicket(), aTicket({ id: SECOND, scale_code: "48240" })], next_cursor: null }]);
    renderPage(<TicketSuggestionsPage id={CONTRACT_ID} />);
    const [first] = await screen.findAllByRole("checkbox", { name: "Selecionar o ticket 48213" });
    await user.click(first as HTMLElement);
    const [second] = screen.getAllByRole("checkbox", { name: "Selecionar o ticket 48240" });
    await user.click(second as HTMLElement);
    await user.click(screen.getByRole("button", { name: "Cancelar" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Descartar a seleção?" });
    expect(within(dialog).getByText("Você marcou 2 tickets. Eles não serão vinculados.")).toBeInTheDocument();
    expect(within(dialog).getByRole("button", { name: "Continuar escolhendo" })).toBeInTheDocument();
    expect(within(dialog).getByRole("button", { name: "Descartar" })).toBeInTheDocument();
  });

  it("explains a closed contract when the link is refused", async () => {
    const user = userEvent.setup();
    serveServiceContract(aServiceContract());
    serveSuggestions([{ data: [aTicket()], next_cursor: null }]);
    server.use(
      http.post("/service-contracts/{id}/tickets", ({ response }) =>
        response(422).json(
          apiError(
            "service_contract_closed",
            "Este contrato de serviço está encerrado e não aceita novos tickets nem medições. Para cobrar de novo, o dono precisa reabrir o contrato.",
          ) as never,
        ),
      ),
    );
    renderPage(<TicketSuggestionsPage id={CONTRACT_ID} />);
    const [first] = await screen.findAllByRole("checkbox", { name: "Selecionar o ticket 48213" });
    await user.click(first as HTMLElement);
    await user.click(screen.getByRole("button", { name: "Vincular 1 ticket" }));
    expect(
      await screen.findByText(
        "Este contrato de serviço está encerrado e não aceita novos tickets nem medições. Para cobrar de novo, o dono precisa reabrir o contrato.",
      ),
    ).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Voltar ao contrato" })).toBeInTheDocument();
  });

  it("keeps the selection when the network fails", async () => {
    const user = userEvent.setup();
    serveServiceContract(aServiceContract());
    serveSuggestions([{ data: [aTicket()], next_cursor: null }]);
    server.use(http.post("/service-contracts/{id}/tickets", () => Response.error() as never));
    renderPage(<TicketSuggestionsPage id={CONTRACT_ID} />);
    const [first] = await screen.findAllByRole("checkbox", { name: "Selecionar o ticket 48213" });
    await user.click(first as HTMLElement);
    await user.click(screen.getByRole("button", { name: "Vincular 1 ticket" }));
    expect(await screen.findByText("Sem conexão com o servidor. Confira a internet e tente de novo.")).toBeInTheDocument();
    expect(screen.getAllByRole("checkbox", { name: "Selecionar o ticket 48213" })[0]).toBeChecked();
  });
});

describe("Contratos de prestação de serviço (QA)", () => {
  it("says every contract has its signed copy when the unsigned filter finds none", async () => {
    serveServiceContracts([]);
    renderPage(<ServiceContractsPage />, { searchParams: "assinado=nao" });
    expect(await screen.findByText("Todos os contratos desta lista têm via assinada.")).toBeInTheDocument();
  });

  it("searches the whole number across every situation", async () => {
    const user = userEvent.setup();
    const served = serveServiceContracts([aServiceContract()]);
    renderPage(<ServiceContractsPage />);
    await screen.findByRole("link", { name: "Contrato de serviço 001/2026 · Prado Cereais" });
    const search = screen.getByRole("textbox", { name: "Buscar contratos de serviço pelo número" });
    await user.type(search, "001/2026{Enter}");
    await waitFor(() => expect(served.queries.at(-1)?.get("number")).toBe("001/2026"));
    expect(served.queries.at(-1)?.get("status")).toBeNull();
  });
});
