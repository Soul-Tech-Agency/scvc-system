import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { aPartner, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";

import { BUYER_ID, PRODUCER_ID } from "../test/factories";
import {
  STEP_NAMES,
  choose,
  continueTo,
  fillAbout,
  fillFixedPrice,
  setupContractForm,
  stepHeading,
} from "../test/contract-form";
import { renderPage, servePartners } from "../test/helpers";
import { ContractCreatePage } from "./contract-form";

vi.mock(
  "next/navigation",
  async () => (await import("@/test/navigation")).nextNavigationMock,
);

vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 5_000 });

const FILIAL_ID = "01960000-0000-7000-8000-0000000000c1";

function setup() {
  const served = setupContractForm();
  servePartners([
    aPartner({
      id: BUYER_ID,
      name: "Empresa B",
      document: "12345678000195",
      types: ["customer"],
    }),
    aPartner({
      id: FILIAL_ID,
      name: "Filial 2 do Grupo",
      document: "12345678000276",
      types: ["customer"],
    }),
    aPartner({ id: PRODUCER_ID, name: "Produtor A" }),
  ]);
  return served;
}

async function addFilial() {
  if (!screen.queryByRole("combobox", { name: "Adicionar comprador" })) {
    await userEvent.click(
      screen.getByRole("button", { name: /Outros compradores/ }),
    );
  }
  await userEvent.click(
    screen.getByRole("combobox", { name: "Adicionar comprador" }),
  );
  await userEvent.click(
    await screen.findByRole("option", { name: /^Filial 2 do Grupo/ }),
  );
}

async function finish() {
  await continueTo(STEP_NAMES.price);
  await fillFixedPrice();
  await continueTo(STEP_NAMES.payment);
  await userEvent.click(screen.getByRole("radio", { name: "Sobre rodas" }));
  await continueTo(STEP_NAMES.delivery);
  await continueTo(STEP_NAMES.saleExtras);
  await userEvent.click(
    screen.getByRole("button", { name: "Cadastrar contrato" }),
  );
}

beforeEach(() => resetNavigation());

describe("ContractCreatePage, other buyers", () => {
  it("asks for the principal first, then sends the other buyers on register", async () => {
    const { bodies } = setup();
    renderPage(<ContractCreatePage />);
    await stepHeading(STEP_NAMES.about);
    await userEvent.click(screen.getByRole("radio", { name: "Venda" }));
    await userEvent.click(
      screen.getByRole("button", { name: /Outros compradores/ }),
    );
    expect(
      screen.getByText("Escolha o comprador primeiro."),
    ).toBeInTheDocument();

    await fillAbout("Venda");
    await addFilial();
    expect(
      screen.getByRole("button", { name: "Remover Filial 2 do Grupo" }),
    ).toBeInTheDocument();
    expect(
      screen.queryByText("Raiz do CNPJ diferente do comprador principal."),
    ).toBeNull();
    await finish();
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toMatchObject({
      kind: "sale",
      partner_id: BUYER_ID,
      additional_buyer_ids: [FILIAL_ID],
    });
  });

  it("keeps the buyers removable after the price turns to-be-fixed", async () => {
    setup();
    renderPage(<ContractCreatePage />);
    await fillAbout("Venda");
    await addFilial();
    await continueTo(STEP_NAMES.price);
    await userEvent.type(screen.getByRole("textbox", { name: "Quantidade" }), "500");
    await userEvent.click(screen.getByRole("radio", { name: "A fixar" }));
    await userEvent.click(screen.getByRole("button", { name: "Voltar" }));
    await stepHeading(STEP_NAMES.about);
    expect(screen.getByText("Contrato a fixar ainda não aceita mais de um comprador.")).toBeInTheDocument();
    expect(screen.queryByRole("combobox", { name: "Adicionar comprador" })).toBeNull();
    await userEvent.click(screen.getByRole("button", { name: "Remover Filial 2 do Grupo" }));
    expect(screen.queryByRole("button", { name: "Remover Filial 2 do Grupo" })).toBeNull();
  });

  it("does not draw the group for a purchase and sends nothing", async () => {
    const { bodies } = setup();
    renderPage(<ContractCreatePage />);
    await fillAbout("Compra");
    expect(
      screen.queryByRole("button", { name: /Outros compradores/ }),
    ).toBeNull();
    await continueTo(STEP_NAMES.price);
    await fillFixedPrice();
    await continueTo(STEP_NAMES.payment);
    await userEvent.click(screen.getByRole("radio", { name: "Sobre rodas" }));
    await continueTo(STEP_NAMES.delivery);
    await continueTo(STEP_NAMES.purchaseExtras);
    await userEvent.click(
      screen.getByRole("button", { name: "Cadastrar contrato" }),
    );
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).not.toHaveProperty("additional_buyer_ids");
  });

  it("takes the new principal out of the list when the buyer changes", async () => {
    setup();
    renderPage(<ContractCreatePage />);
    await fillAbout("Venda");
    await addFilial();
    await choose("Comprador", "Filial 2 do Grupo");
    await waitFor(() =>
      expect(
        screen.queryByRole("button", { name: "Remover Filial 2 do Grupo" }),
      ).toBeNull(),
    );
    expect(
      await screen.findAllByText(
        "Filial 2 do Grupo saiu da lista de outros compradores.",
      ),
    ).not.toHaveLength(0);
  });

  it("blocks the barter while there are other buyers", async () => {
    setup();
    renderPage(<ContractCreatePage />);
    await fillAbout("Venda");
    await addFilial();
    await continueTo(STEP_NAMES.price);
    await fillFixedPrice();
    await continueTo(STEP_NAMES.payment);
    await userEvent.click(screen.getByRole("radio", { name: "Sobre rodas" }));
    await userEvent.click(screen.getByRole("button", { name: "Continuar" }));
    await stepHeading(STEP_NAMES.barter);
    expect(
      screen.getByText(
        "A troca ainda não aceita mais de um comprador. Tire os outros compradores para montar a troca.",
      ),
    ).toBeInTheDocument();
  });

  it("shows an API refusal under the list, back on the first step", async () => {
    setup();
    server.use(
      http.post("/contracts", ({ response }) =>
        response(422).json(
          errorBody(
            "invalid",
            "Um comprador aparece mais de uma vez.",
            "additional_buyer_ids",
          ),
        ),
      ),
    );
    renderPage(<ContractCreatePage />);
    await fillAbout("Venda");
    await addFilial();
    await finish();
    await stepHeading(STEP_NAMES.about);
    const message = await screen.findByText(
      "Um comprador aparece mais de uma vez.",
    );
    expect(message).toBeInTheDocument();
    const group = message.closest("[data-state]") as HTMLElement;
    expect(
      within(group).getByRole("combobox", { name: "Adicionar comprador" }),
    ).toHaveAccessibleDescription("Um comprador aparece mais de uma vez.");
  });
});
