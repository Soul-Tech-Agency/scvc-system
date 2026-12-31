import { act, configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { NuqsTestingAdapter } from "nuqs/adapters/testing";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { setActiveCompanyId } from "@/lib/active-company";
import { notify } from "@/lib/notify";
import { aCompany, aPartner, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { renderInCompany, restrictedTo } from "@/test/render";

import { CARRIER_ID, FREIGHT_ID, TICKET_ID, aFreight, aTicket } from "../test/factories";
import { renderPage, serveFreight, servePartners, serveTickets } from "../test/helpers";
import { FreightCreatePage, FreightEditPage } from "./freight-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 40_000 });
configure({ asyncUtilTimeout: 5_000 });

const alfa = aPartner({ id: CARRIER_ID, name: "Transp. Alfa", types: ["carrier"] });

function setup() {
  servePartners([alfa]);
  serveTickets([aTicket()]);
  const bodies: unknown[] = [];
  server.use(
    http.post("/freights", async ({ request, response }) => {
      bodies.push(await request.json());
      return response(201).json({ data: aFreight() });
    }),
    http.patch("/freights/{id}", async ({ request, response }) => {
      bodies.push(await request.json());
      return response(200).json({ data: aFreight() });
    }),
    http.get("/invoices", ({ response }) =>
      response(200).json({ data: [], meta: { page: 1, per_page: 100, total: 0 } }),
    ),
  );
  return bodies;
}

function plain(element: HTMLElement): string {
  return (element.textContent ?? "").replace(/ /g, " ");
}

async function chooseMethod(label: string) {
  await userEvent.click(screen.getByRole("combobox", { name: "Forma de cobrança" }));
  await userEvent.click(await screen.findByRole("option", { name: label }));
}

describe("FreightCreatePage", () => {
  beforeEach(() => resetNavigation());

  it("finds the ticket by its code and decides who pays from it", async () => {
    const bodies = setup();
    const success = vi.spyOn(notify, "success");
    renderPage(<FreightCreatePage />);

    const code = screen.getByRole("textbox", { name: "Código do ticket" });
    await waitFor(() => expect(code).toHaveFocus());
    await userEvent.type(code, "48213{Enter}");
    expect(await screen.findByText("Ticket 48213 · Saída · Soja · 18.000 kg líquidos · 14/10/2026")).toBeInTheDocument();
    expect(screen.getByText("Ticket 48213 encontrado.")).toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Transportadora" })).toHaveTextContent("Transp. Alfa"));
    expect(screen.getByText("Sugerida")).toBeInTheDocument();

    await userEvent.click(screen.getByRole("radio", { name: /^CIF/ }));
    expect(screen.getByText("A companhia paga este frete: é uma saída com CIF.")).toBeInTheDocument();
    expect(screen.getByText("Campos do pagamento mostrados")).toBeInTheDocument();

    await chooseMethod("Por tonelada");
    expect(screen.getByRole("textbox", { name: "Toneladas" })).toHaveValue("18,000");
    expect(screen.getByText("Peso líquido do ticket: 18,000 t. Você pode mudar.")).toBeInTheDocument();
    await userEvent.type(screen.getByRole("textbox", { name: "Valor por tonelada" }), "30000");
    expect(plain(screen.getByText(/^Valor do frete/, { ignore: "[role=status]" }))).toBe("Valor do frete: R$ 5.400,00");
    await userEvent.type(screen.getByRole("textbox", { name: "Vencimento da conta a pagar" }), "20112026");
    await userEvent.click(screen.getByRole("button", { name: "Registrar frete" }));

    await waitFor(() => expect(success).toHaveBeenCalledWith("Frete registrado."));
    expect(router.push).toHaveBeenCalledWith("/financeiro/fretes");
    expect(bodies).toEqual([
      {
        carrier_id: CARRIER_ID,
        terms: "cif",
        ticket_id: TICKET_ID,
        payment: { method: "per_ton", rate: 30_000, due_on: "2026-11-20", measure: "18" },
      },
    ]);
  });

  it("says when no ticket has the code and lets the person choose who pays without one", async () => {
    const bodies = setup();
    renderPage(<FreightCreatePage />);
    await userEvent.type(screen.getByRole("textbox", { name: "Código do ticket" }), "999");
    await userEvent.click(screen.getByRole("button", { name: "Buscar" }));
    expect(await screen.findAllByText("Nenhum ticket com este código.")).not.toHaveLength(0);

    await userEvent.click(screen.getByRole("button", { name: "Registrar frete" }));
    expect(await screen.findByText("Escolha a transportadora.")).toBeInTheDocument();
    expect(screen.getByText("Escolha a condição do frete.")).toBeInTheDocument();
    expect(screen.getByText("Escolha quem paga o frete.")).toBeInTheDocument();

    await userEvent.click(screen.getByRole("combobox", { name: "Transportadora" }));
    await userEvent.click(await screen.findByRole("option", { name: /^Transp\. Alfa/ }));
    await userEvent.click(screen.getByRole("radio", { name: /^FOB/ }));
    await userEvent.click(screen.getByRole("radio", { name: "O outro lado paga" }));
    expect(
      screen.getByText("O outro lado paga este frete. Aqui ele fica só registrado, sem conta a pagar."),
    ).toBeInTheDocument();
    await userEvent.type(screen.getByRole("textbox", { name: "Valor informado pela transportadora (opcional)" }), "320000");
    await userEvent.click(screen.getByRole("button", { name: "Registrar frete" }));
    await waitFor(() =>
      expect(bodies).toEqual([{ carrier_id: CARRIER_ID, terms: "fob", company_pays: false, informed_value: 320_000 }]),
    );
  });

  it("starts from the ticket of the link and goes back to it", async () => {
    setup();
    renderPage(<FreightCreatePage />, { searchParams: `?ticket=${TICKET_ID}` });
    expect(await screen.findByText(/^Ticket 48213 · Saída/)).toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Transportadora" })).toHaveFocus());
    await userEvent.click(screen.getByRole("radio", { name: /^FOB/ }));
    expect(screen.getByText("O outro lado paga este frete: é uma saída com FOB.")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Registrar frete" }));
    await waitFor(() => expect(router.push).toHaveBeenCalledWith(`/balanca/tickets/${TICKET_ID}`));
  });

  it("keeps the person in the field when the page is drawn again", async () => {
    setup();
    const { rerender } = renderPage(<FreightCreatePage />);
    await waitFor(() => expect(screen.getByRole("textbox", { name: "Código do ticket" })).toHaveFocus());
    const fob = screen.getByRole("radio", { name: /^FOB/ });
    await userEvent.click(fob);
    rerender(
      <NuqsTestingAdapter searchParams="" hasMemory>
        <FreightCreatePage />
      </NuqsTestingAdapter>,
    );
    expect(fob).toHaveFocus();
  });

  it("goes to the list, and not to the ticket, when another tab changed the company", async () => {
    setup();
    renderPage(<FreightCreatePage />, { searchParams: `?ticket=${TICKET_ID}` });
    await screen.findByText(/^Ticket 48213 · Saída/);
    await userEvent.click(screen.getByRole("radio", { name: /^FOB/ }));
    act(() => setActiveCompanyId("another-company"));
    await userEvent.click(screen.getByRole("button", { name: "Registrar frete" }));
    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/financeiro/fretes"));
    expect(router.push).toHaveBeenCalledTimes(1);
  });

  it("has no ticket field on a farm", async () => {
    setup();
    renderInCompany(
      <NuqsTestingAdapter hasMemory>
        <FreightCreatePage />
      </NuqsTestingAdapter>,
      { company: aCompany({ kind: "farm" }) },
    );
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Transportadora" })).toHaveFocus());
    expect(screen.queryByRole("textbox", { name: "Código do ticket" })).not.toBeInTheDocument();
    expect(screen.getByRole("radio", { name: "A companhia paga" })).toBeInTheDocument();
  });

  it("tells a grain merchant without ticket:read that the tickets are not available", () => {
    setup();
    renderPage(<FreightCreatePage />, { membership: restrictedTo("freight:create", "partner:read") });
    expect(screen.getByText("Você não tem permissão para ver os tickets.")).toBeInTheDocument();
  });
});

describe("FreightEditPage", () => {
  beforeEach(() => resetNavigation());

  it("locks the ticket, who pays and the terms of a freight with a ticket and sends only what changed", async () => {
    const bodies = setup();
    serveFreight(() => aFreight());
    renderPage(<FreightEditPage id={FREIGHT_ID} />);
    expect(await screen.findByRole("heading", { level: 1, name: "Frete de Transp. Alfa" })).toBeInTheDocument();
    expect(screen.getByText("Ticket 48213")).toBeInTheDocument();
    expect(screen.getByText("Para mudar quem paga, remova este frete e registre outro.")).toBeInTheDocument();
    expect(screen.getByText("CIF: O vendedor paga o frete.")).toBeInTheDocument();
    expect(screen.queryByRole("radio", { name: /^CIF/ })).not.toBeInTheDocument();
    expect(screen.getByText("A conta a pagar do frete é atualizada junto.")).toBeInTheDocument();
    expect(screen.getByRole("textbox", { name: "Toneladas" })).toHaveValue("18");
    expect(screen.getByRole("heading", { level: 2, name: "Notas fiscais" })).toBeInTheDocument();

    const due = screen.getByRole("textbox", { name: "Vencimento da conta a pagar" });
    await userEvent.clear(due);
    await userEvent.type(due, "25112026");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() =>
      expect(bodies).toEqual([
        { payment: { method: "per_ton", rate: 30_000, due_on: "2026-11-25", measure: "18" } },
      ]),
    );
    expect(router.push).toHaveBeenCalledWith("/financeiro/fretes");
  });

  it("sends nothing when nothing changed", async () => {
    const bodies = setup();
    const success = vi.spyOn(notify, "success");
    serveFreight(() => aFreight());
    renderPage(<FreightEditPage id={FREIGHT_ID} />);
    await userEvent.click(await screen.findByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Alterações salvas."));
    expect(bodies).toEqual([]);
  });

  it("keeps the carrier and the payment of a freight whose conta has a baixa", async () => {
    setup();
    serveFreight(() => aFreight({ ticket_id: null, ticket_scale_code: null, title_has_settlements: true }));
    renderPage(<FreightEditPage id={FREIGHT_ID} />);
    expect(
      await screen.findByText(
        "A conta a pagar deste frete já tem baixa, então a transportadora, o valor e o vencimento não podem mudar. Para mudá-los, estorne a baixa na conta.",
      ),
    ).toBeInTheDocument();
    expect(screen.queryByRole("combobox", { name: "Transportadora" })).not.toBeInTheDocument();
    expect(screen.queryByRole("textbox", { name: "Valor por tonelada" })).not.toBeInTheDocument();
    expect(screen.getByRole("radio", { name: /^FOB/ })).toBeInTheDocument();
  });

  it("sends who can't reverse the baixa of its conta to who can", async () => {
    setup();
    serveFreight(() => aFreight({ ticket_id: null, ticket_scale_code: null, title_has_settlements: true }));
    renderPage(<FreightEditPage id={FREIGHT_ID} />, {
      membership: restrictedTo("freight:read", "freight:update", "partner:read"),
    });
    expect(await screen.findByText(/Para mudá-los, peça a quem pode estornar a baixa na conta\.$/)).toBeInTheDocument();
  });

  it("shows the API's refusal of a change of who pays", async () => {
    setup();
    serveFreight(() => aFreight({ ticket_id: null, ticket_scale_code: null }));
    server.use(
      http.patch("/freights/{id}", ({ response }) =>
        response(422).json(
          errorBody(
            "freight_payer_fixed",
            "Quem paga o frete não muda depois de registrado. Remova o frete e registre de novo.",
          ),
        ),
      ),
    );
    renderPage(<FreightEditPage id={FREIGHT_ID} />);
    await userEvent.click(await screen.findByRole("radio", { name: /^FOB/ }));
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent("Quem paga o frete não muda depois de registrado.");
    expect(within(alert).getByRole("link", { name: "Ver a conta a pagar" })).toBeInTheDocument();
  });

  it("sends who can't register the freight again to who can", async () => {
    setup();
    serveFreight(() => aFreight());
    renderPage(<FreightEditPage id={FREIGHT_ID} />, {
      membership: restrictedTo("freight:read", "freight:update", "freight:delete", "partner:read"),
    });
    expect(
      await screen.findByText("Para mudar quem paga, peça a quem pode remover e registrar o frete de novo."),
    ).toBeInTheDocument();
  });

  it("shows the freight read-only without freight:update", async () => {
    setup();
    serveFreight(() => aFreight());
    renderPage(<FreightEditPage id={FREIGHT_ID} />, { membership: restrictedTo("freight:read") });
    expect(await screen.findByText("Você pode ver estes dados, mas não pode alterá-los.")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Salvar" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Remover frete" })).not.toBeInTheDocument();
  });

  it("shows the not-found state", async () => {
    server.use(
      http.get("/freights/{id}", ({ response }) => response(404).json(errorBody("not_found", "Registro não encontrado."))),
    );
    renderPage(<FreightEditPage id={FREIGHT_ID} />);
    expect(await screen.findByRole("link", { name: "Voltar para fretes" })).toBeInTheDocument();
  });
});
