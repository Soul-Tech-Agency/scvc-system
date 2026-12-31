import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { addDays, todayInBrasilia } from "@/lib/period";
import { aCompany, aHarvest, aPartner, aProduct } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { restrictedTo } from "@/test/render";

import { renderPage, serveHarvests, servePartners, serveProducts } from "../../test/helpers";
import { CONTRACT_ID, HARVEST_ID, PARTNER_ID, PRODUCT_ID, aLink, aServiceContract } from "../test/factories";
import { apiError, serveLinks, serveNextNumber, serveServiceContract } from "../test/serve";
import { waiverSentence } from "../lib/names";
import { ServiceContractEditPage, ServiceContractNewPage, registerBody } from "./service-contract-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const TODAY = todayInBrasilia();
const PREFILL = `cliente=${PARTNER_ID}&produto=${PRODUCT_ID}&safra=${HARVEST_ID}`;

function setup({ number = "005/2026" }: { number?: string | null } = {}) {
  servePartners([aPartner({ id: PARTNER_ID, name: "Prado Cereais" })]);
  serveProducts([aProduct({ id: PRODUCT_ID, name: "Soja" })]);
  serveHarvests([
    aHarvest({ id: HARVEST_ID, name: "Soja 2026/27", starts_on: addDays(TODAY, -10), ends_on: addDays(TODAY, 100) }),
  ]);
  serveNextNumber(number);
  const bodies: Record<string, unknown>[] = [];
  server.use(
    http.post("/service-contracts", async ({ request, response }) => {
      const body = (await request.json()) as Record<string, unknown>;
      bodies.push(body);
      return response(201).json({ data: aServiceContract({ number: "005/2026" }) });
    }),
  );
  return { bodies };
}

async function next() {
  await userEvent.click(screen.getByRole("button", { name: "Continuar" }));
}

async function heading(name: string | RegExp) {
  return screen.findByRole("heading", { level: 2, name });
}

describe("ServiceContractNewPage", () => {
  it("leaves the end of the period empty for a harvest that ended before it starts", async () => {
    setup();
    serveHarvests([
      aHarvest({ id: HARVEST_ID, name: "Soja 2000/01", starts_on: "2000-09-01", ends_on: "2001-04-30" }),
    ]);
    const { queryClient } = renderPage(<ServiceContractNewPage />, { searchParams: PREFILL });
    await heading("Serviços e preços");
    await userEvent.click(screen.getByRole("checkbox", { name: "Limpeza" }));
    await userEvent.click(screen.getByRole("radio", { name: "Por saca" }));
    await userEvent.type(screen.getByRole("textbox", { name: /Preço da limpeza/ }), "150");
    await next();
    await heading("Período e pagamento");
    await waitFor(() => expect(queryClient.isFetching()).toBe(0));
    expect(screen.getByRole("textbox", { name: "Período, até" })).toHaveValue("");
  });

  it("registers a contract with a typed price and never sends a trading field", async () => {
    const { bodies } = setup();
    const success = vi.spyOn(notify, "success").mockImplementation(() => undefined as never);
    renderPage(<ServiceContractNewPage />, { searchParams: PREFILL });

    await heading("Serviços e preços");
    expect(screen.queryByRole("textbox", { name: /Preço da limpeza/ })).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("checkbox", { name: "Limpeza" }));
    const price = screen.getByRole("textbox", { name: /Preço da limpeza/ });
    expect(price).toBeDisabled();
    expect(screen.getByText("Escolha como cobrar primeiro.")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("radio", { name: "Por saca" }));
    await userEvent.type(screen.getByRole("textbox", { name: /Preço da limpeza/ }), "150");
    expect(screen.getByText("Exemplo: um ticket de 30.000 kg (500,00 sc) paga R$ 750,00.")).toBeInTheDocument();
    await next();

    await heading("Período e pagamento");
    await userEvent.click(screen.getByRole("radio", { name: /No dia da medição/ }));
    expect(screen.getAllByText("Cada medição é cobrada no dia dela.").length).toBeGreaterThan(0);
    await next();
    await heading(/Estimativa e observações/);
    await next();
    await heading("Conferir");
    expect(screen.getByText("R$ 1,50 por saca")).toBeInTheDocument();
    expect(screen.getByText("005/2026")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar contrato de serviço" }));

    await waitFor(() => expect(bodies).toHaveLength(1));
    const body = bodies[0] ?? {};
    expect(body).toEqual({
      partner_id: PARTNER_ID,
      product_id: PRODUCT_ID,
      harvest_id: HARVEST_ID,
      lines: [{ service_type: "cleaning", pricing: "per_sack", price: 150 }],
      billing_basis: "net_before_discounts",
      delivery_from: TODAY,
      delivery_until: addDays(TODAY, 100),
      payment_modality: "on_delivery",
    });
    expect(success).toHaveBeenCalledWith("Contrato de serviço 005/2026 cadastrado.");
  });

  it("asks for at least one service", async () => {
    setup();
    renderPage(<ServiceContractNewPage />, { searchParams: PREFILL });
    await heading("Serviços e preços");
    await next();
    expect(await screen.findByText("Escolha pelo menos um serviço.")).toBeInTheDocument();
  });

  it("asks the base moisture only for the per-point drying and values the example", async () => {
    setup();
    renderPage(<ServiceContractNewPage />, { searchParams: PREFILL });
    await heading("Serviços e preços");
    await userEvent.click(screen.getByRole("checkbox", { name: "Secagem" }));
    await userEvent.click(screen.getByRole("radio", { name: "Por ponto de umidade" }));
    await userEvent.type(screen.getByRole("textbox", { name: /Preço da secagem/ }), "100");
    await userEvent.type(screen.getByRole("textbox", { name: /Umidade base da secagem/ }), "14");
    expect(
      screen.getByText(
        "Exemplo: um ticket de 30.000 kg com 18% de umidade, base 14%, paga 4 pontos × 500,00 sc × R$ 1,00 = R$ 2.000,00.",
      ),
    ).toBeInTheDocument();
    await userEvent.click(screen.getByRole("radio", { name: "Por saca" }));
    expect(screen.queryByRole("textbox", { name: /Umidade base/ })).not.toBeInTheDocument();
  });

  it("suggests the next number on the first step", async () => {
    setup();
    renderPage(<ServiceContractNewPage />);
    const number = await screen.findByRole("textbox", { name: /Número do contrato/ });
    await waitFor(() => expect(number).toHaveValue("005/2026"));
    expect(screen.getByText(/Sugerido pelo sistema/)).toBeInTheDocument();
    await userEvent.clear(number);
    await userEvent.type(number, "77/2026");
    expect(
      screen.getByText("Os contratos de serviço têm numeração própria, separada dos contratos de compra e venda."),
    ).toBeInTheDocument();
  });

  it("says when the number could not be suggested", async () => {
    setup({ number: null });
    renderPage(<ServiceContractNewPage />);
    expect(
      await screen.findByText("Não foi possível buscar o próximo número. Deixe em branco: o sistema escolhe ao salvar."),
    ).toBeInTheDocument();
  });

  it("explains the automatic waiver without a field", async () => {
    setup();
    renderPage(<ServiceContractNewPage />, { searchParams: PREFILL });
    await heading("Serviços e preços");
    await userEvent.click(screen.getByRole("checkbox", { name: "Limpeza" }));
    await userEvent.click(screen.getByRole("radio", { name: "Por tonelada" }));
    await userEvent.type(screen.getByRole("textbox", { name: /Preço da limpeza/ }), "9500");
    await next();
    await heading("Período e pagamento");
    await userEvent.click(screen.getByRole("radio", { name: /No dia da medição/ }));
    await next();
    await heading(/Estimativa e observações/);
    expect(
      screen.getByText(
        /^Taxa de secagem e limpeza: as retiradas de Soja deste cliente não pagam a taxa de secagem e limpeza até as sacas medidas nos tickets vinculados ao contrato, até 30 dias depois do fim do período \(\d{2}\/\d{2}\/\d{4}\)\. O que passar paga a taxa\.$/,
      ),
    ).toBeInTheDocument();
    expect(screen.queryByRole("checkbox", { name: "Isenta taxa de retirada" })).not.toBeInTheDocument();
    await next();
    await heading("Conferir");
    const term = screen.getByText("Taxa de secagem e limpeza");
    expect(term.tagName).toBe("DT");
    expect(term.nextElementSibling?.tagName).toBe("DD");
    expect(term.nextElementSibling).toHaveTextContent(
      /^as retiradas de Soja deste cliente não pagam a taxa de secagem e limpeza até as sacas medidas nos tickets vinculados ao contrato, até 30 dias depois do fim do período \(\d{2}\/\d{2}\/\d{4}\)\. O que passar paga a taxa\.$/,
    );
    for (const list of document.querySelectorAll("dl")) {
      for (const child of Array.from(list.children)) {
        expect(["DIV", "DT", "DD"]).toContain(child.tagName);
      }
    }
  });

  it("leaves the waiver's end date out when it passes the year 9999", () => {
    expect(waiverSentence("Soja", "9999-12-31")).toMatch(/até 30 dias depois do fim do período\. O que passar paga a taxa\.$/);
  });

  it("shows NotAvailableState on a farm", async () => {
    setup();
    renderPage(<ServiceContractNewPage />, { company: aCompany({ kind: "farm" }) });
    expect(await screen.findByText("Esta área não existe para a sua companhia")).toBeInTheDocument();
  });

  it("shows ForbiddenState without service_contract:create", async () => {
    setup();
    renderPage(<ServiceContractNewPage />, { membership: restrictedTo("service_contract:read") });
    expect(await screen.findByText("Sem permissão para ver esta página")).toBeInTheDocument();
  });
});

describe("ServiceContractEditPage", () => {
  it("sends who can't reverse a medição to who can, on what is locked", async () => {
    serveServiceContract(aServiceContract());
    serveLinks([aLink()]);
    renderPage(<ServiceContractEditPage id={CONTRACT_ID} />, {
      membership: restrictedTo("service_contract:read", "service_contract:update"),
    });
    const locked = "Já há medição confirmada. Peça a quem pode estornar as medições para mudar.";
    expect((await screen.findAllByText(locked)).length).toBeGreaterThan(0);
  });

  it("locks what a billed contract can no longer change and sends only the changes", async () => {
    serveServiceContract(aServiceContract());
    serveLinks([aLink()]);
    const bodies: unknown[] = [];
    server.use(
      http.patch("/service-contracts/{id}", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(200).json({ data: aServiceContract() });
      }),
    );
    renderPage(<ServiceContractEditPage id={CONTRACT_ID} />);
    expect(await screen.findByText("Há tickets vinculados. Desvincule os tickets para trocar.")).toBeInTheDocument();
    expect(screen.getAllByText("Já há medição confirmada. Estorne as medições para mudar.").length).toBeGreaterThan(0);
    expect(screen.queryByRole("textbox", { name: /Preço da limpeza/ })).not.toBeInTheDocument();
    await userEvent.type(screen.getByRole("textbox", { name: /Observações/ }), "Ok");
    await userEvent.click(screen.getByRole("button", { name: "Salvar alterações" }));
    await waitFor(() => expect(bodies).toEqual([{ version: 3, notes: "Ok" }]));
  });

  it("shows the stale-form alert on 409", async () => {
    serveServiceContract(aServiceContract({ figures: { billed_amount: 0, billed_grams: 0, open: 0, received: 0, progress: null } }));
    serveLinks([]);
    server.use(
      http.patch("/service-contracts/{id}", ({ response }) =>
        response(409).json(apiError("conflict", "Conflito.")),
      ),
    );
    renderPage(<ServiceContractEditPage id={CONTRACT_ID} />);
    await userEvent.type(await screen.findByRole("textbox", { name: /Observações/ }), "x");
    await userEvent.click(screen.getByRole("button", { name: "Salvar alterações" }));
    const alert = await screen.findByText(/foi alterado por outra pessoa/);
    expect(alert).toHaveTextContent("Ao atualizar, o que você digitou se perde.");
    expect(within(alert.closest("[role='alert']") as HTMLElement).getByRole("button", { name: "Atualizar" })).toBeInTheDocument();
  });

  it("is read-only on a closed contract", async () => {
    serveServiceContract(aServiceContract({ status: "closed", closed_at: "2026-11-20T15:00:00Z" }));
    serveLinks([]);
    renderPage(<ServiceContractEditPage id={CONTRACT_ID} />);
    expect(await screen.findByText(/Este contrato foi encerrado em 20\/11\/2026/)).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Reabrir contrato" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Salvar alterações" })).not.toBeInTheDocument();
  });

  it("shows the not-found state", async () => {
    serveServiceContract(aServiceContract({ id: "other" }));
    serveLinks([]);
    renderPage(<ServiceContractEditPage id={CONTRACT_ID} />);
    expect(await screen.findByText("Registro não encontrado")).toBeInTheDocument();
  });
});

describe("the number sent to register", () => {
  const values = {
    number: "005/2026",
    numberTouched: true,
    numberSuggestion: "005/2026",
    partner_id: PARTNER_ID,
    product_id: PRODUCT_ID,
    harvest_id: HARVEST_ID,
    lines: [],
    billing_basis: "net_before_discounts",
    delivery_from: TODAY,
    delivery_until: TODAY,
    payment_modality: "on_delivery",
  } as unknown as Parameters<typeof registerBody>[0];

  it("is left to the server when the typed one is the suggested one, and sent when it differs", () => {
    expect(registerBody(values)).not.toHaveProperty("number");
    expect(registerBody({ ...values, number: "CT-7781" })).toMatchObject({ number: "CT-7781" });
    expect(registerBody({ ...values, number: "CT-7781", numberTouched: false })).not.toHaveProperty("number");
  });
});
