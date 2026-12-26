import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { aPartner, aPartnerListItem, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { CARRIER_ID, FREIGHT_ID, TITLE_ID, aFreight, aTicket } from "../test/factories";
import { renderPage, serveFreight, servePartners, serveTickets } from "../test/helpers";
import { FreightCreatePage, FreightEditPage } from "./freight-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 40_000 });
configure({ asyncUtilTimeout: 5_000 });

const NETWORK = "Sem conexão com o servidor. Confira a internet e tente de novo.";
const LOST =
  "Não recebemos a resposta do servidor. O registro pode ter sido salvo. Envie de novo: se já foi salvo, nada será duplicado.";
const INTERNAL = "Erro interno. Tente novamente.";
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

async function chooseCarrier() {
  await userEvent.click(screen.getByRole("combobox", { name: "Transportadora" }));
  await userEvent.click(await screen.findByRole("option", { name: /^Transp\. Alfa/ }));
}

async function fillCompanyPays() {
  await chooseCarrier();
  await userEvent.click(screen.getByRole("radio", { name: /^CIF/ }));
  await userEvent.click(screen.getByRole("radio", { name: "A companhia paga" }));
  await chooseMethod("Valor fixo");
  await userEvent.type(screen.getByRole("textbox", { name: "Valor do frete" }), "150000");
  await userEvent.type(screen.getByRole("textbox", { name: "Vencimento da conta a pagar" }), "20112026");
}

describe("FreightCreatePage: the payment", () => {
  beforeEach(() => resetNavigation());

  it("works the value out per hour with a measure in hours", async () => {
    const bodies = setup();
    renderPage(<FreightCreatePage />, { searchParams: "" });
    await chooseCarrier();
    await userEvent.click(screen.getByRole("radio", { name: /^FOB/ }));
    await userEvent.click(screen.getByRole("radio", { name: "A companhia paga" }));
    await chooseMethod("Por hora");

    expect(screen.getByRole("textbox", { name: "Valor por hora" })).toBeInTheDocument();
    expect(screen.getByText("por hora")).toBeInTheDocument();
    const hours = screen.getByRole("textbox", { name: "Horas" });
    expect(screen.getByText("h")).toBeInTheDocument();
    await userEvent.type(screen.getByRole("textbox", { name: "Valor por hora" }), "12000");
    await userEvent.type(hours, "7,5");
    expect(plain(screen.getByText(/^Valor do frete/, { ignore: "[role=status]" }))).toBe("Valor do frete: R$ 900,00");
    await userEvent.type(screen.getByRole("textbox", { name: "Vencimento da conta a pagar" }), "20112026");
    await userEvent.click(screen.getByRole("button", { name: "Registrar frete" }));

    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toEqual({
      carrier_id: CARRIER_ID,
      terms: "fob",
      company_pays: true,
      payment: { method: "per_hour", rate: 12_000, due_on: "2026-11-20", measure: "7.5" },
    });
  });

  it("keeps a fixed value with no measure at all", async () => {
    const bodies = setup();
    renderPage(<FreightCreatePage />);
    await fillCompanyPays();

    expect(screen.queryByRole("textbox", { name: /Quilômetros|Toneladas|Horas/ })).not.toBeInTheDocument();
    expect(plain(screen.getByText(/^Valor do frete: /, { ignore: "[role=status]" }))).toBe("Valor do frete: R$ 1.500,00");
    await userEvent.click(screen.getByRole("button", { name: "Registrar frete" }));

    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toEqual({
      carrier_id: CARRIER_ID,
      terms: "cif",
      company_pays: true,
      payment: { method: "fixed", rate: 150_000, due_on: "2026-11-20" },
    });
  });

  it("asks for each part of the payment with the spec's words", async () => {
    setup();
    renderPage(<FreightCreatePage />);
    await chooseCarrier();
    await userEvent.click(screen.getByRole("radio", { name: /^CIF/ }));
    await userEvent.click(screen.getByRole("radio", { name: "A companhia paga" }));
    await userEvent.click(screen.getByRole("button", { name: "Registrar frete" }));

    expect(await screen.findByText("Escolha a forma de cobrança.")).toBeInTheDocument();
    expect(screen.getByText("Informe o vencimento.")).toBeInTheDocument();

    await chooseMethod("Por km");
    await userEvent.click(screen.getByRole("button", { name: "Registrar frete" }));
    expect(await screen.findByText("Informe o valor.")).toBeInTheDocument();
    expect(screen.getByText("Informe a medida.")).toBeInTheDocument();
  });

  it("refuses a measure of zero and one with more than three decimals", async () => {
    setup();
    renderPage(<FreightCreatePage />);
    await chooseCarrier();
    await userEvent.click(screen.getByRole("radio", { name: /^CIF/ }));
    await userEvent.click(screen.getByRole("radio", { name: "A companhia paga" }));
    await chooseMethod("Por km");
    await userEvent.type(screen.getByRole("textbox", { name: "Valor por km" }), "850");
    await userEvent.type(screen.getByRole("textbox", { name: "Vencimento da conta a pagar" }), "20112026");

    const km = screen.getByRole("textbox", { name: "Quilômetros" });
    await userEvent.type(km, "0");
    await userEvent.click(screen.getByRole("button", { name: "Registrar frete" }));
    expect(await screen.findByText("A medida deve ser maior que zero.")).toBeInTheDocument();

    await userEvent.clear(km);
    await userEvent.type(km, "1,2345");
    await userEvent.click(screen.getByRole("button", { name: "Registrar frete" }));
    expect(await screen.findByText("Use até 3 casas decimais.")).toBeInTheDocument();
  });

  it("refuses a measure too large to keep exact", async () => {
    setup();
    renderPage(<FreightCreatePage />);
    await chooseCarrier();
    await userEvent.click(screen.getByRole("radio", { name: /^CIF/ }));
    await userEvent.click(screen.getByRole("radio", { name: "A companhia paga" }));
    await chooseMethod("Por km");
    await userEvent.type(screen.getByRole("textbox", { name: "Quilômetros" }), "99999999999999999");
    await userEvent.click(screen.getByRole("button", { name: "Registrar frete" }));

    expect(await screen.findByText("Quantidade grande demais. Confira o número.")).toBeInTheDocument();
  });

  it("refuses a rate too large to keep exact", async () => {
    setup();
    renderPage(<FreightCreatePage />);
    await chooseCarrier();
    await userEvent.click(screen.getByRole("radio", { name: /^CIF/ }));
    await userEvent.click(screen.getByRole("radio", { name: "A companhia paga" }));
    await chooseMethod("Valor fixo");
    await userEvent.click(screen.getByRole("textbox", { name: "Valor do frete" }));
    await userEvent.paste("99999999999999999");
    await userEvent.click(screen.getByRole("button", { name: "Registrar frete" }));

    expect(await screen.findByText("Informe um valor de até R$ 100.000.000.000,00.")).toBeInTheDocument();
  });

  it("asks for a rate above zero", async () => {
    setup();
    renderPage(<FreightCreatePage />);
    await chooseCarrier();
    await userEvent.click(screen.getByRole("radio", { name: /^CIF/ }));
    await userEvent.click(screen.getByRole("radio", { name: "A companhia paga" }));
    await chooseMethod("Valor fixo");
    await userEvent.type(screen.getByRole("textbox", { name: "Valor do frete" }), "0");
    await userEvent.click(screen.getByRole("button", { name: "Registrar frete" }));

    expect(await screen.findByText("Informe um valor maior que zero.")).toBeInTheDocument();
  });

  it("announces the payment fields when the payer becomes the company", async () => {
    setup();
    renderPage(<FreightCreatePage />);
    await userEvent.click(screen.getByRole("radio", { name: "A companhia paga" }));

    expect(screen.getByText("Campos do pagamento mostrados")).toBeInTheDocument();
    expect(screen.getByRole("combobox", { name: "Forma de cobrança" })).toBeInTheDocument();
    await userEvent.click(screen.getByRole("radio", { name: "O outro lado paga" }));
    expect(screen.queryByRole("combobox", { name: "Forma de cobrança" })).not.toBeInTheDocument();
    expect(
      screen.getByRole("textbox", { name: "Valor informado pela transportadora (opcional)" }),
    ).toBeInTheDocument();
  });

  it("explains CIF and FOB in visible text, not in a tooltip", () => {
    setup();
    renderPage(<FreightCreatePage />);

    expect(screen.getByText("O vendedor paga o frete.")).toBeInTheDocument();
    expect(screen.getByText("O comprador paga o frete.")).toBeInTheDocument();
  });

  it("registers for an entrada with CIF as paid by the other side", async () => {
    servePartners([alfa]);
    serveTickets([aTicket({ direction: "inbound" })]);
    renderPage(<FreightCreatePage />, { searchParams: "?ticket=01960000-0000-7000-8000-0000000001e1" });
    await screen.findByText(/^Ticket 48213 · Entrada/);
    await userEvent.click(screen.getByRole("radio", { name: /^CIF/ }));

    expect(screen.getByText("O outro lado paga este frete: é uma entrada com CIF.")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("radio", { name: /^FOB/ }));
    expect(screen.getByText("A companhia paga este frete: é uma entrada com FOB.")).toBeInTheDocument();
  });
});

describe("FreightCreatePage: the ticket", () => {
  beforeEach(() => resetNavigation());

  it("writes the weighing date of the ticket in Brasília time", async () => {
    servePartners([alfa]);
    serveTickets([aTicket({ second_weighing_at: "2026-10-15T02:30:00Z" })]);
    renderPage(<FreightCreatePage />);

    await userEvent.type(screen.getByRole("textbox", { name: "Código do ticket" }), "48213{Enter}");
    expect(await screen.findByText("Ticket 48213 · Saída · Soja · 18.000 kg líquidos · 14/10/2026")).toBeInTheDocument();
  });

  it("offers a choice when two scales have the same code", async () => {
    servePartners([alfa]);
    serveTickets([
      aTicket({ id: "t-a", scale_name: "Balança da matriz" }),
      aTicket({ id: "t-b", scale_name: "Balança do silo" }),
    ]);
    renderPage(<FreightCreatePage />);

    await userEvent.type(screen.getByRole("textbox", { name: "Código do ticket" }), "48213{Enter}");
    await userEvent.click(await screen.findByRole("combobox", { name: "Escolha o ticket" }));
    expect(await screen.findByRole("option", { name: "Ticket 48213 · Balança da matriz · 14/10/2026" })).toBeInTheDocument();
    expect(screen.getByRole("option", { name: "Ticket 48213 · Balança do silo · 14/10/2026" })).toBeInTheDocument();
  });

  it("changes the ticket with Trocar and asks for the code again", async () => {
    servePartners([alfa]);
    serveTickets([aTicket()]);
    renderPage(<FreightCreatePage />);

    await userEvent.type(screen.getByRole("textbox", { name: "Código do ticket" }), "48213{Enter}");
    await userEvent.click(await screen.findByRole("button", { name: "Trocar" }));
    expect(screen.getByRole("textbox", { name: "Código do ticket" })).toBeInTheDocument();
    expect(screen.queryByText(/^Ticket 48213 · Saída/)).not.toBeInTheDocument();
  });
});

describe("FreightCreatePage: the measure from the ticket", () => {
  beforeEach(() => resetNavigation());

  it("does not carry the tons of the ticket into a measure in km or hours", async () => {
    servePartners([alfa]);
    serveTickets([aTicket()]);
    renderPage(<FreightCreatePage />);

    await userEvent.type(screen.getByRole("textbox", { name: "Código do ticket" }), "48213{Enter}");
    await screen.findByText(/^Ticket 48213 · Saída/);
    await userEvent.click(screen.getByRole("radio", { name: /^CIF/ }));
    await chooseMethod("Por tonelada");
    expect(screen.getByRole("textbox", { name: "Toneladas" })).toHaveValue("18,000");

    await chooseMethod("Por km");
    expect(screen.getByRole("textbox", { name: "Quilômetros" })).toHaveValue("");
  });

  it("keeps the tons the person typed when the method goes back to per tonelada", async () => {
    servePartners([alfa]);
    serveTickets([aTicket()]);
    renderPage(<FreightCreatePage />);

    await userEvent.type(screen.getByRole("textbox", { name: "Código do ticket" }), "48213{Enter}");
    await screen.findByText(/^Ticket 48213 · Saída/);
    await userEvent.click(screen.getByRole("radio", { name: /^CIF/ }));
    await chooseMethod("Por tonelada");
    const tons = screen.getByRole("textbox", { name: "Toneladas" });
    await userEvent.clear(tons);
    await userEvent.type(tons, "17,5");
    await chooseMethod("Por tonelada");
    expect(screen.getByRole("textbox", { name: "Toneladas" })).toHaveValue("17,5");
  });
});

describe("FreightCreatePage: API failures", () => {
  beforeEach(() => resetNavigation());

  async function fillAndSubmit() {
    renderPage(<FreightCreatePage />);
    await fillCompanyPays();
    await userEvent.click(screen.getByRole("button", { name: "Registrar frete" }));
  }

  it("shows a lost answer in an alert and keeps what was typed", async () => {
    setup();
    server.use(http.post("/freights", () => HttpResponse.error()));
    await fillAndSubmit();

    expect(await screen.findByText(LOST)).toBeInTheDocument();
    expect(screen.getByRole("textbox", { name: "Valor do frete" })).toHaveValue("1.500,00");
    expect(screen.getByRole("textbox", { name: "Vencimento da conta a pagar" })).toHaveValue("20/11/2026");
    expect(screen.getByRole("button", { name: "Registrar frete" })).toBeEnabled();
  });

  it("shows a 500 as a lost answer and keeps the form", async () => {
    setup();
    server.use(http.post("/freights", ({ response }) => response(500).json(errorBody("internal", INTERNAL))));
    await fillAndSubmit();

    expect(await screen.findByText(LOST)).toBeInTheDocument();
    expect(screen.getByRole("textbox", { name: "Valor do frete" })).toHaveValue("1.500,00");
  });

  it("shows a removed carrier or ticket in an Alert at the top and fetches the pickers again", async () => {
    setup();
    let partnerReads = 0;
    server.use(
      http.post("/freights", ({ response }) => response(404).json(errorBody("not_found", "Registro não encontrado."))),
      http.get("/partners", ({ response }) => {
        partnerReads += 1;
        return response(200).json({ data: [alfa].map(aPartnerListItem), meta: { page: 1, per_page: 20, total: 1 } });
      }),
    );
    renderPage(<FreightCreatePage />);
    await fillCompanyPays();
    const before = partnerReads;
    await userEvent.click(screen.getByRole("button", { name: "Registrar frete" }));

    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent("Registro não encontrado.");
    await waitFor(() => expect(alert).toHaveFocus());
    await waitFor(() => expect(partnerReads).toBeGreaterThan(before));
  });

  it("places the API's refusal of the rate and of the measure under their fields", async () => {
    setup();
    server.use(
      http.post("/freights", ({ response }) =>
        response(422).json(errorBody("invalid", "O valor por quilômetro é grande demais.", "payment.rate")),
      ),
    );
    renderPage(<FreightCreatePage />);
    await fillCompanyPays();
    await userEvent.click(screen.getByRole("button", { name: "Registrar frete" }));

    await waitFor(() =>
      expect(screen.getByRole("textbox", { name: "Valor do frete" })).toHaveAccessibleDescription(
        /O valor por quilômetro é grande demais\./,
      ),
    );
  });

  it("places the API's refusal of the due date under the date", async () => {
    setup();
    server.use(
      http.post("/freights", ({ response }) =>
        response(422).json(errorBody("invalid", "O vencimento é inválido.", "payment.due_on")),
      ),
    );
    renderPage(<FreightCreatePage />);
    await fillCompanyPays();
    await userEvent.click(screen.getByRole("button", { name: "Registrar frete" }));

    await waitFor(() =>
      expect(screen.getByRole("textbox", { name: "Vencimento da conta a pagar" })).toHaveAccessibleDescription(
        /O vencimento é inválido\./,
      ),
    );
  });

  it("shows a 409 conflict with an Atualizar that tells the typing is lost", async () => {
    setup();
    server.use(
      http.post("/freights", ({ response }) =>
        response.untyped(
          Response.json(errorBody("conflict", "O frete mudou ao mesmo tempo."), { status: 409 }),
        ),
      ),
    );
    await fillAndSubmit();

    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent("O frete mudou ao mesmo tempo.");
    expect(alert).toHaveTextContent("Ao atualizar, o que você digitou se perde.");
    expect(within(alert).getByRole("button", { name: "Atualizar" })).toBeInTheDocument();
  });

  it("shows a 403 in an Alert at the top", async () => {
    setup();
    server.use(
      http.post("/freights", ({ response }) =>
        response(403).json(errorBody("forbidden", "Você não tem permissão para esta ação.")),
      ),
    );
    await fillAndSubmit();

    expect(await screen.findByRole("alert")).toHaveTextContent("Você não tem permissão para esta ação.");
  });

  it("keeps the button disabled without permission to read the partners", () => {
    setup();
    renderPage(<FreightCreatePage />, { membership: restrictedTo("freight:create", "ticket:read") });

    expect(screen.getAllByText("Você não tem permissão para ver os parceiros.").length).toBeGreaterThan(0);
    expect(screen.getByRole("button", { name: "Registrar frete" })).toBeDisabled();
  });

  it("asks before throwing away what was typed", async () => {
    setup();
    renderPage(<FreightCreatePage />);
    await chooseCarrier();
    await userEvent.click(screen.getByRole("button", { name: "Cancelar" }));

    const dialog = await screen.findByRole("alertdialog", { name: "Descartar as alterações?" });
    await userEvent.click(within(dialog).getByRole("button", { name: "Descartar" }));
    expect(router.push).toHaveBeenCalledWith("/financeiro/fretes");
  });
});

describe("FreightEditPage: the states", () => {
  beforeEach(() => resetNavigation());

  it("sends the new informed value of a freight the other side pays, and null when it is cleared", async () => {
    const bodies = setup();
    serveFreight(() =>
      aFreight({
        ticket_id: null,
        ticket_scale_code: null,
        terms: "fob",
        company_pays: false,
        payment: null,
        informed_value: 320_000,
        title_id: null,
        title_has_settlements: null,
      }),
    );
    renderPage(<FreightEditPage id={FREIGHT_ID} />);

    const informed = await screen.findByRole("textbox", { name: "Valor informado pela transportadora (opcional)" });
    expect(informed).toHaveValue("3.200,00");
    expect(screen.queryByText("A conta a pagar do frete é atualizada junto.")).not.toBeInTheDocument();
    await userEvent.clear(informed);
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    await waitFor(() => expect(bodies).toEqual([{ informed_value: null }]));
  });

  it("lets the terms of a freight with no ticket change and sends only them", async () => {
    const bodies = setup();
    serveFreight(() => aFreight({ ticket_id: null, ticket_scale_code: null }));
    renderPage(<FreightEditPage id={FREIGHT_ID} />);

    await userEvent.click(await screen.findByRole("radio", { name: /^FOB/ }));
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    await waitFor(() => expect(bodies).toEqual([{ terms: "fob" }]));
  });

  it("stays where the member went when a save ends after the form was left", async () => {
    setup();
    serveFreight(() => aFreight({ ticket_id: null, ticket_scale_code: null }));
    let answer = () => {};
    const waiting = new Promise<void>((resolve) => (answer = resolve));
    const sent = vi.fn();
    server.use(
      http.patch("/freights/{id}", async ({ response }) => {
        sent();
        await waiting;
        return response(200).json({ data: aFreight() });
      }),
    );
    const success = vi.spyOn(notify, "success");
    success.mockClear();
    const { unmount } = renderPage(<FreightEditPage id={FREIGHT_ID} />);
    await userEvent.click(await screen.findByRole("radio", { name: /^FOB/ }));
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(sent).toHaveBeenCalled());
    unmount();
    answer();
    await waitFor(() => expect(success).toHaveBeenCalled());
    expect(router.push).not.toHaveBeenCalled();
  });

  it("shows the API's refusal for a baixa with a link to the conta", async () => {
    setup();
    serveFreight(() => aFreight({ ticket_id: null, ticket_scale_code: null }));
    server.use(
      http.patch("/freights/{id}", ({ response }) =>
        response(422).json(errorBody("title_has_settlements", "A conta a pagar do frete já tem baixa.")),
      ),
    );
    renderPage(<FreightEditPage id={FREIGHT_ID} />);

    const due = await screen.findByRole("textbox", { name: "Vencimento da conta a pagar" });
    await userEvent.clear(due);
    await userEvent.type(due, "25112026");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent("A conta a pagar do frete já tem baixa.");
    expect(within(alert).getByRole("link", { name: "Ver a conta a pagar" })).toHaveAttribute(
      "href",
      `/financeiro/contas-a-pagar/${TITLE_ID}`,
    );
  });

  it("asks to reload when the freight changed meanwhile", async () => {
    setup();
    let reads = 0;
    server.use(
      http.get("/freights/{id}", ({ response }) => {
        reads += 1;
        return response(200).json({ data: aFreight({ ticket_id: null, ticket_scale_code: null }) });
      }),
      http.patch("/freights/{id}", ({ response }) =>
        response(409).json(errorBody("conflict", "O frete foi alterado por outra pessoa.")),
      ),
    );
    renderPage(<FreightEditPage id={FREIGHT_ID} />);

    const due = await screen.findByRole("textbox", { name: "Vencimento da conta a pagar" });
    await userEvent.clear(due);
    await userEvent.type(due, "25112026");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent("Ao atualizar, o que você digitou se perde.");
    const before = reads;
    await userEvent.click(within(alert).getByRole("button", { name: "Atualizar" }));
    await waitFor(() => expect(reads).toBeGreaterThan(before));
    await waitFor(() =>
      expect(screen.getByRole("textbox", { name: "Vencimento da conta a pagar" })).toHaveValue("20/11/2026"),
    );
  });

  it("shows a network failure on saving in a toast and keeps the new date", async () => {
    setup();
    serveFreight(() => aFreight({ ticket_id: null, ticket_scale_code: null }));
    server.use(http.patch("/freights/{id}", () => HttpResponse.error()));
    const error = vi.spyOn(notify, "error");
    renderPage(<FreightEditPage id={FREIGHT_ID} />);

    const due = await screen.findByRole("textbox", { name: "Vencimento da conta a pagar" });
    await userEvent.clear(due);
    await userEvent.type(due, "25112026");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    await waitFor(() => expect(error).toHaveBeenCalledWith(NETWORK));
    expect(due).toHaveValue("25/11/2026");
  });

  it("removes the freight from its page with the focus going on to the list", async () => {
    setup();
    serveFreight(() => aFreight());
    server.use(http.delete("/freights/{id}", ({ response }) => response(200).json({ data: aFreight() })));
    const success = vi.spyOn(notify, "success");
    renderPage(<FreightEditPage id={FREIGHT_ID} />);

    await userEvent.click(await screen.findByRole("button", { name: "Remover frete" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Remover o frete de Transp. Alfa?" });
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover" }));

    await waitFor(() => expect(success).toHaveBeenCalledWith("Frete removido."));
    expect(router.push).toHaveBeenCalledWith("/financeiro/fretes");
  });

  it("shows the forbidden state when the API answers 403 on loading", async () => {
    server.use(
      http.get("/freights/{id}", ({ response }) =>
        response(403).json(errorBody("forbidden", "Você não tem permissão para esta ação.")),
      ),
    );
    renderPage(<FreightEditPage id={FREIGHT_ID} />);

    expect(await screen.findByRole("heading", { name: "Sem permissão para ver esta página" })).toBeInTheDocument();
  });

  it("shows the carrier of a freight whose carrier was removed", async () => {
    setup();
    serveFreight(() => aFreight({ carrier_name: null, title_has_settlements: true }));
    renderPage(<FreightEditPage id={FREIGHT_ID} />);

    expect(await screen.findByRole("heading", { level: 1, name: "Frete de Transportadora removida" })).toBeInTheDocument();
    expect(screen.getByText("Transportadora removida")).toBeInTheDocument();
  });
});
