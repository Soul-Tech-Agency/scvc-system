import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { restrictedTo } from "@/test/render";

import { renderPage } from "../../test/helpers";
import { CONTRACT_ID, aServiceContract, aTicket } from "../test/factories";
import { apiError, serveServiceContract, serveSuggestions } from "../test/serve";
import { TicketSuggestionsPage } from "./ticket-suggestions-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const FIRST = aTicket();
const SECOND = aTicket({ id: "01960000-0000-7000-8000-000000000102", scale_code: "48240", moisture_values: ["16.0", "1.0"] });
const THIRD = aTicket({ id: "01960000-0000-7000-8000-000000000103", scale_code: "48271", moisture_values: [] });

function serveLink(handler: (ids: string[]) => Response | Promise<Response>) {
  const bodies: unknown[] = [];
  server.use(
    http.post("/service-contracts/{id}/tickets", async ({ request }) => {
      const body = (await request.json()) as { ticket_ids: string[] };
      bodies.push(body);
      return handler(body.ticket_ids) as never;
    }),
  );
  return bodies;
}

describe("TicketSuggestionsPage", () => {
  it("lists the suggestions and links the chosen tickets", async () => {
    const user = userEvent.setup();
    serveServiceContract(aServiceContract());
    serveSuggestions([{ data: [FIRST, SECOND], next_cursor: null }]);
    const success = vi.spyOn(notify, "success").mockImplementation(() => undefined as never);
    const bodies = serveLink(() =>
      Response.json({ data: [], canceled_shortfall_charge_ids: [], reduced_shortfall_charges: [] }, { status: 201 }),
    );
    renderPage(<TicketSuggestionsPage id={CONTRACT_ID} />);

    expect(
      await screen.findByText(
        "Entradas de Soja de Porto Cereais, já lançadas no estoque, pesadas de 01/11/2026 a 31/12/2026 e que ainda não estão em nenhum contrato de serviço.",
      ),
    ).toBeInTheDocument();
    const [box] = await screen.findAllByRole("checkbox", { name: "Selecionar o ticket 48213" });
    expect(screen.getAllByText("Não cobrável").length).toBeGreaterThan(0);
    expect(screen.getAllByText("Este ticket só poderá ser cobrado depois de corrigido na balança.").length).toBeGreaterThan(0);
    expect(screen.getByText("Todos os tickets foram carregados.")).toBeInTheDocument();
    await user.click(box as HTMLElement);
    expect(screen.getAllByText(/1 selecionados · 30\.120\s?kg · 502,00\s?sc/).length).toBeGreaterThan(0);
    await user.click(screen.getByRole("button", { name: "Vincular 1 ticket" }));
    await waitFor(() => expect(bodies).toEqual([{ ticket_ids: [FIRST.id] }]));
    expect(success).toHaveBeenCalledWith("1 ticket vinculado.", {});
  });

  it("says which pending charges the link canceled or reduced", async () => {
    const user = userEvent.setup();
    serveServiceContract(aServiceContract());
    serveSuggestions([{ data: [FIRST, SECOND], next_cursor: null }]);
    const success = vi.spyOn(notify, "success").mockImplementation(() => undefined as never);
    serveLink(() =>
      Response.json(
        {
          data: [],
          canceled_shortfall_charge_ids: ["01960000-0000-7000-8000-000000000901"],
          reduced_shortfall_charges: [
            { id: "01960000-0000-7000-8000-000000000902", quantity_before: 1_800_000, quantity_after: 600_000, cause: "ticket_linked" },
          ],
        },
        { status: 201 },
      ),
    );
    renderPage(<TicketSuggestionsPage id={CONTRACT_ID} />);
    const [box] = await screen.findAllByRole("checkbox", { name: "Selecionar o ticket 48213" });
    await user.click(box as HTMLElement);
    await user.click(screen.getByRole("button", { name: "Vincular 1 ticket" }));
    await waitFor(() =>
      expect(success).toHaveBeenCalledWith(
        "1 ticket vinculado. Taxas de retirada a cobrar: 1 cancelada, 1 reduzida. O saldo voltou.",
        { duration: 10_000 },
      ),
    );
  });

  it("loads the next leva by itself while a page comes back empty", async () => {
    serveServiceContract(aServiceContract());
    const served = serveSuggestions([
      { data: [], next_cursor: "c1" },
      { data: [THIRD], next_cursor: "c2" },
      { data: [], next_cursor: null },
    ]);
    renderPage(<TicketSuggestionsPage id={CONTRACT_ID} />);
    expect((await screen.findAllByRole("checkbox", { name: "Selecionar o ticket 48271" })).length).toBeGreaterThan(0);
    expect(served.queries.map((query) => query.get("after"))).toEqual([null, "c1"]);
    expect(screen.getByText("1 ticket carregado")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Carregar mais tickets" })).toBeInTheDocument();
  });

  it("selects the loaded tickets with the header checkbox", async () => {
    const user = userEvent.setup();
    serveServiceContract(aServiceContract());
    serveSuggestions([{ data: [FIRST, SECOND, THIRD], next_cursor: null }]);
    renderPage(<TicketSuggestionsPage id={CONTRACT_ID} />);
    await user.click(await screen.findByRole("checkbox", { name: "Selecionar os tickets carregados" }));
    expect(screen.getByRole("button", { name: "Vincular 3 tickets" })).toBeEnabled();
  });

  it("names the refused ticket and lets the clerk take it out", async () => {
    const user = userEvent.setup();
    serveServiceContract(aServiceContract());
    serveSuggestions([{ data: [FIRST, SECOND], next_cursor: null }]);
    const message = "Este ticket já está vinculado a um contrato de serviço.";
    serveLink(() => Response.json(apiError("ticket_already_linked", message, { ticket_id: SECOND.id }), { status: 422 }));
    renderPage(<TicketSuggestionsPage id={CONTRACT_ID} />);
    await user.click(await screen.findByRole("checkbox", { name: "Selecionar os tickets carregados" }));
    await user.click(screen.getByRole("button", { name: "Vincular 2 tickets" }));
    expect(await screen.findByText(`Nenhum ticket foi vinculado. O ticket 48240: ${message}`)).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Tirar o ticket 48240 da seleção" }));
    expect(screen.getByRole("button", { name: "Vincular 1 ticket" })).toBeInTheDocument();
  });

  it("explains a conflict", async () => {
    const user = userEvent.setup();
    serveServiceContract(aServiceContract());
    serveSuggestions([{ data: [FIRST], next_cursor: null }]);
    serveLink(() => Response.json(apiError("conflict", "Conflito."), { status: 409 }));
    renderPage(<TicketSuggestionsPage id={CONTRACT_ID} />);
    const [box] = await screen.findAllByRole("checkbox", { name: "Selecionar o ticket 48213" });
    await user.click(box as HTMLElement);
    await user.click(screen.getByRole("button", { name: "Vincular 1 ticket" }));
    expect(
      await screen.findByText(
        "Algum ticket da seleção foi vinculado por outra pessoa. Nada foi vinculado. Atualize a lista e tente de novo.",
      ),
    ).toBeInTheDocument();
  });

  it("shows the empty state", async () => {
    serveServiceContract(aServiceContract());
    serveSuggestions([{ data: [], next_cursor: null }]);
    renderPage(<TicketSuggestionsPage id={CONTRACT_ID} />);
    expect(await screen.findByText("Nenhum ticket para sugerir")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Voltar ao contrato" })).toBeInTheDocument();
  });

  it("does not suggest on a closed contract", async () => {
    serveServiceContract(aServiceContract({ status: "closed" }));
    const served = serveSuggestions([{ data: [FIRST], next_cursor: null }]);
    renderPage(<TicketSuggestionsPage id={CONTRACT_ID} />);
    expect(await screen.findByText("Este contrato de serviço está encerrado e não recebe mais tickets.")).toBeInTheDocument();
    expect(served.queries).toHaveLength(0);
  });

  it("needs service_contract:update", async () => {
    serveServiceContract(aServiceContract());
    renderPage(<TicketSuggestionsPage id={CONTRACT_ID} />, { membership: restrictedTo("service_contract:read") });
    expect(await screen.findByText("Sem permissão para ver esta página")).toBeInTheDocument();
  });
});
