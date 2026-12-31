import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { seriousAxeViolations } from "@/test/axe";
import { resetNavigation } from "@/test/navigation";

import { aMark, cameras, CAMERA_QUOTES } from "../test/factories";
import { BUYER, errorJson, member, renderPage, serveMe, serveNames, servePost, serveQuotePatch, serveRequest, serveSettings } from "../test/helpers";
import { PurchaseRequestPage } from "./purchase-request-page";
import { MARK_FELL } from "./quote-dialog";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);
vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const row = async (store: string) => (await screen.findByText(store)).closest("tr") as HTMLElement;

async function openMenu(store: string) {
  await userEvent.click(await screen.findByRole("button", { name: `Ações da cotação ${store}` }));
}

async function addQuoteDialog() {
  await userEvent.click(await screen.findByRole("button", { name: "Adicionar cotação" }));
  return within(await screen.findByRole("dialog", { name: "Adicionar cotação" }));
}

describe("a quote's model, quantity, freight, link and note", () => {
  beforeEach(() => {
    resetNavigation();
    vi.spyOn(notify, "success");
    vi.spyOn(notify, "error");
    serveMe();
    serveNames();
    serveSettings(false);
  });

  it("shows them with the server's totals and a safe link", async () => {
    serveRequest(cameras({ quotes: [...CAMERA_QUOTES, { ...CAMERA_QUOTES[2], id: "cam-d", store_name: "Loja D", link: "javascript:alert(1)" }] }));
    renderPage(<PurchaseRequestPage id="request-20" />, { membership: BUYER });

    const first = within(await row("Loja A"));
    expect(first.getByText("Modelo 1")).toBeInTheDocument();
    expect(first.getByText("Frete: R$ 80,00")).toBeInTheDocument();
    expect(first.getByText("R$ 2.080,00")).toBeInTheDocument();
    expect(first.getByRole("link", { name: "Link (Loja A): loja-a.example (abre em outra aba)" })).toHaveAttribute("rel", "noopener noreferrer");
    const kit = within(await row("Loja B"));
    expect(kit.getByText("Quantidade nesta loja: 2 unidades")).toBeInTheDocument();
    expect(kit.getByText("Anotação: Kit com 4")).toBeInTheDocument();
    expect(within(await row("Loja D")).queryByRole("link")).not.toBeInTheDocument();
    expect(screen.queryByText(/Total de cada loja/)).not.toBeInTheDocument();
    expect(screen.getByText("Da tarefa nº 12")).toBeInTheDocument();
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("registers them all and previews the total with the freight (AC-2, AC-3)", async () => {
    serveRequest(cameras());
    const recorded = servePost("quotes", cameras());
    renderPage(<PurchaseRequestPage id="request-20" />, { membership: BUYER });
    const dialog = await addQuoteDialog();

    await userEvent.type(dialog.getByRole("combobox", { name: "Loja" }), "Loja E");
    await userEvent.type(dialog.getByRole("textbox", { name: "Link" }), "ftp://loja-e.example");
    await userEvent.type(dialog.getByRole("textbox", { name: "Produto ou modelo" }), "Modelo 3");
    await userEvent.type(dialog.getByRole("textbox", { name: /^Preço por unidade/ }), "25000");
    await userEvent.type(dialog.getByRole("textbox", { name: "Frete" }), "8000");
    expect(dialog.getAllByText("Total da loja: R$ 2.080,00").length).toBeGreaterThan(0);
    await userEvent.click(dialog.getByRole("button", { name: "Mais campos" }));
    await userEvent.type(dialog.getByRole("textbox", { name: "Quantidade nesta loja" }), "2");
    expect(dialog.getAllByText("Total da loja: R$ 580,00").length).toBeGreaterThan(0);
    await userEvent.type(dialog.getByRole("textbox", { name: "Anotação" }), "Kit");
    await userEvent.click(dialog.getByRole("button", { name: "Salvar cotação" }));

    expect(await dialog.findByText("Cole um endereço que comece com http:// ou https://.")).toBeInTheDocument();
    expect(recorded.bodies).toEqual([]);
    await userEvent.clear(dialog.getByRole("textbox", { name: "Link" }));
    await userEvent.type(dialog.getByRole("textbox", { name: "Link" }), "https://loja-e.example/3");
    await userEvent.click(dialog.getByRole("button", { name: "Salvar cotação" }));
    await waitFor(() =>
      expect(recorded.bodies).toEqual([
        {
          store_name: "Loja E",
          link: "https://loja-e.example/3",
          model: "Modelo 3",
          product_unit_price: 25000,
          service_unit_price: 0,
          freight: 8000,
          quantity: "2",
          notes: "Kit",
          version: 3,
        },
      ]),
    );
  });

  it("puts the API's refusal of a field under it", async () => {
    serveRequest(cameras());
    servePost("quotes", { status: 422, body: errorJson("invalid", "O produto ou modelo tem caracteres inválidos.", "model") });
    renderPage(<PurchaseRequestPage id="request-20" />, { membership: BUYER });
    const dialog = await addQuoteDialog();
    await userEvent.type(dialog.getByRole("combobox", { name: "Loja" }), "Loja E");
    await userEvent.type(dialog.getByRole("textbox", { name: /^Preço por unidade/ }), "100");
    await userEvent.click(dialog.getByRole("button", { name: "Salvar cotação" }));
    expect(await dialog.findByText("O produto ou modelo tem caracteres inválidos.")).toBeInTheDocument();
    expect(dialog.getByRole("textbox", { name: "Produto ou modelo" })).toHaveAttribute("aria-invalid", "true");
  });

  it("clears a field with null and says to choose again when the mark falls (AC-7)", async () => {
    serveRequest(cameras({ mark: aMark() }));
    const recorded = serveQuotePatch(cameras({ mark: null, version: 4 }));
    renderPage(<PurchaseRequestPage id="request-20" />, { membership: BUYER });
    await openMenu("Loja A");
    await userEvent.click(await screen.findByRole("menuitem", { name: "Corrigir cotação" }));
    const dialog = within(await screen.findByRole("dialog", { name: "Corrigir cotação" }));
    await userEvent.clear(dialog.getByRole("textbox", { name: "Link" }));
    await userEvent.clear(dialog.getByRole("textbox", { name: "Frete" }));
    await userEvent.click(dialog.getByRole("button", { name: "Salvar" }));

    await waitFor(() => expect(notify.success).toHaveBeenCalledWith(MARK_FELL));
    expect(recorded.bodies).toEqual([{ link: null, freight: 0, version: 3 }]);
  });
});

describe("the marked quote", () => {
  beforeEach(() => {
    resetNavigation();
    vi.spyOn(notify, "success");
    vi.spyOn(notify, "error");
    serveMe();
    serveNames();
    serveSettings(false);
  });

  it("marks a dearer quote, naming the cheaper one, with an optional reason", async () => {
    serveRequest(cameras());
    const recorded = servePost("mark", cameras({ mark: aMark({ reason: "Entrega antes" }), version: 4 }));
    renderPage(<PurchaseRequestPage id="request-20" />, { membership: BUYER });
    await openMenu("Loja A");
    await userEvent.click(await screen.findByRole("menuitem", { name: "Escolher esta" }));
    const element = await screen.findByRole("dialog", { name: "Escolher Loja A?" });
    const dialog = within(element);
    expect(dialog.getByText("R$ 2.080,00")).toBeInTheDocument();
    expect(dialog.getByText("R$ 280,00")).toBeInTheDocument();
    expect(dialog.getByText("Há uma mais barata: Loja B, Modelo 2, R$ 1.800,00.")).toBeInTheDocument();
    expect(dialog.getByText("Escolher não compra nada. Dá para mudar até a compra.")).toBeInTheDocument();
    expect(await seriousAxeViolations(document, { modalOpen: true })).toEqual([]);
    await userEvent.type(dialog.getByRole("textbox", { name: /Por que não escolheu o menor preço\?/ }), "Entrega antes");
    await userEvent.click(dialog.getByRole("button", { name: "Escolher esta" }));

    expect(await screen.findByText("Escolhida: Loja A, R$ 2.080,00 · Motivo: Entrega antes · R$ 280,00 a mais que o menor preço.")).toBeInTheDocument();
    expect(within(await row("Loja A")).getByText("Escolhida")).toBeInTheDocument();
    expect(recorded.bodies).toEqual([{ quote_id: "cam-a", reason: "Entrega antes", version: 3 }]);
  });

  it("carries the reason to the purchase and takes the mark off", async () => {
    serveRequest(cameras({ mark: aMark({ reason: "Entrega antes" }) }));
    const recorded = servePost("unmark", cameras({ version: 4 }));
    renderPage(<PurchaseRequestPage id="request-20" />, { membership: BUYER });
    await userEvent.click(await screen.findByRole("button", { name: "Marcar compra (Loja A)" }));
    const dialog = within(await screen.findByRole("dialog"));
    expect(dialog.getByRole("textbox", { name: "Por que não escolheu o menor preço?" })).toHaveValue("Entrega antes");
    expect(dialog.getByText("Total com frete")).toBeInTheDocument();
    await userEvent.click(dialog.getByRole("button", { name: "Voltar" }));

    await openMenu("Loja A");
    await userEvent.click(await screen.findByRole("menuitem", { name: "Tirar a escolha" }));
    await waitFor(() => expect(notify.success).toHaveBeenCalledWith("Escolha retirada."));
    expect(recorded.bodies).toEqual([{ version: 3 }]);
    expect(screen.queryByText("Escolhida")).not.toBeInTheDocument();
  });

  it("offers Atualizar when someone else changed the request", async () => {
    serveRequest(cameras());
    servePost("mark", { status: 409, body: errorJson("conflict", "Este registro foi alterado por outra pessoa.") });
    renderPage(<PurchaseRequestPage id="request-20" />, { membership: BUYER });
    await openMenu("Loja B");
    await userEvent.click(await screen.findByRole("menuitem", { name: "Escolher esta" }));
    const dialog = within(await screen.findByRole("dialog", { name: "Escolher Loja B?" }));
    expect(dialog.queryByRole("textbox")).not.toBeInTheDocument();
    await userEvent.click(dialog.getByRole("button", { name: "Escolher esta" }));
    expect(await dialog.findByText("Este registro foi alterado por outra pessoa.")).toBeInTheDocument();
    serveRequest(cameras({ version: 9, quotes: CAMERA_QUOTES.map((quote) => (quote.id === "cam-b" ? { ...quote, total: 190000 } : quote)) }));
    const recorded = servePost("mark", cameras({ version: 10 }));
    await userEvent.click(dialog.getByRole("button", { name: "Atualizar" }));
    expect(await dialog.findByText("O pedido mudou. O que você digitou continua aqui.")).toBeInTheDocument();
    expect(dialog.getAllByText("R$ 1.900,00").length).toBeGreaterThan(0);
    expect(dialog.queryByText("Este registro foi alterado por outra pessoa.")).not.toBeInTheDocument();
    expect(await seriousAxeViolations(document, { modalOpen: true })).toEqual([]);
    await userEvent.click(dialog.getByRole("button", { name: "Escolher esta" }));
    await waitFor(() => expect(recorded.bodies).toEqual([{ quote_id: "cam-b", version: 9 }]));
  });

  it("gives only the files to who only reads the prices", async () => {
    serveRequest(cameras({ mark: aMark() }));
    renderPage(<PurchaseRequestPage id="request-20" />, { membership: member(["purchase_request:read", "quote:read"]) });
    expect(await screen.findByText("Escolhida")).toBeInTheDocument();
    await userEvent.click(screen.getAllByRole("button", { name: /Ações da cotação/ })[0]);
    expect((await screen.findAllByRole("menuitem")).map((item) => item.textContent)).toEqual(["Arquivos"]);
  });
});
