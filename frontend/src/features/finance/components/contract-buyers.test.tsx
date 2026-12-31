import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { aPartner, aPartnerDetail, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import type { Contract } from "../api/contracts";
import { BUYER_ID, SALE_CONTRACT_ID, aSaleContract } from "../test/factories";
import { renderPage, serveContract, serveContractLinks, serveFixations, servePartners, serveSales } from "../test/helpers";
import { setupContractForm } from "../test/contract-form";
import { ContractEditPage } from "./contract-form";
import { ContractPage } from "./contract-page";
import { ContractBuyersEditor, cnpjRoot, rootDiffers } from "./contract-buyers-editor";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 40_000 });
configure({ asyncUtilTimeout: 5_000 });

const FILIAL_ID = "01960000-0000-7000-8000-0000000000c1";
const OUTRO_ID = "01960000-0000-7000-8000-0000000000c2";
const SEM_DOC_ID = "01960000-0000-7000-8000-0000000000c3";

const partners = [
  aPartner({ id: BUYER_ID, name: "Empresa B", document: "12345678000195" }),
  aPartner({ id: FILIAL_ID, name: "Empresa B Filial 2", document: "12345678000276" }),
  aPartner({ id: OUTRO_ID, name: "Outro Grupo Ltda", document: "98765432000110" }),
];

const buyers = (extra: { id: string; name: string; document: string }[]) => [
  { partner_id: BUYER_ID, name: "Empresa B", document: "12345678000195", principal: true },
  ...extra.map((each) => ({ partner_id: each.id, name: each.name, document: each.document, principal: false })),
];

const barterOf = (): NonNullable<Contract["barter"]> => ({
  input_purchases: [
    { id: "ip-1", purchased_on: "2025-09-10", invoice_number: "1234", total: 12_000_000, payable_open_amount: 4_800_000 },
  ],
  value: 12_000_000,
  quantity: 1_000 * 60_000,
  offset_value: 7_200_000,
  remaining_value: 4_800_000,
  remaining_quantity: 400 * 60_000,
});

const withBuyers = aSaleContract({
  pricing: "fixed",
  price_per_sack: 6_000,
  additional_buyers_count: 2,
  buyers: buyers([
    { id: FILIAL_ID, name: "Empresa B Filial 2", document: "12345678000276" },
    { id: OUTRO_ID, name: "Outro Grupo Ltda", document: "98765432000110" },
  ]),
});

function serve(contract: Contract) {
  serveContract(() => contract);
  serveFixations(() => []);
  serveContractLinks(() => []);
  serveSales(() => []);
  servePartners(partners);
}

beforeEach(() => resetNavigation());

describe("contract buyers helpers", () => {
  it("compares the CNPJ root only when both are CNPJs", () => {
    expect(cnpjRoot("12345678000195")).toBe("12345678");
    expect(cnpjRoot("52998224725")).toBeNull();
    expect(rootDiffers("12345678000195", "12345678000276")).toBe(false);
    expect(rootDiffers("12345678000195", "98765432000110")).toBe(true);
    expect(rootDiffers("12345678000195", "52998224725")).toBe(false);
    expect(rootDiffers(null, "98765432000110")).toBe(false);
    expect(cnpjRoot(null)).toBeNull();
    expect(rootDiffers("12345678000195", null)).toBe(false);
  });
});

describe("ContractPage, other buyers", () => {
  it("lists the other buyers with the root note only where the root differs", async () => {
    serve(withBuyers);
    renderPage(<ContractPage id={SALE_CONTRACT_ID} />);
    await screen.findByRole("heading", { level: 1, name: /Empresa B/ });
    const about = screen.getByRole("heading", { level: 2, name: "O contrato" }).closest("section") as HTMLElement;
    const items = within(about).getAllByRole("listitem").filter((item) => /Filial 2|Outro Grupo/.test(item.textContent ?? ""));
    expect(items).toHaveLength(2);
    expect(items[0]).toHaveTextContent("12.345.678/0002-76");
    expect(items[0]).not.toHaveTextContent("Raiz do CNPJ diferente");
    expect(items[1]).toHaveTextContent("98.765.432/0001-10");
    expect(items[1]).toHaveTextContent("Raiz do CNPJ diferente do comprador principal.");
  });

  it("does not draw the row without other buyers, and hides the button for a contract a fixar", async () => {
    serve(aSaleContract({ pricing: "to_be_fixed", buyers: buyers([]) }));
    renderPage(<ContractPage id={SALE_CONTRACT_ID} />);
    await screen.findByRole("heading", { level: 1, name: /Empresa B/ });
    expect(screen.queryByText("Outros compradores")).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Mudar os compradores" })).not.toBeInTheDocument();
  });

  it("hides the button without contract:update", async () => {
    serve(withBuyers);
    renderPage(<ContractPage id={SALE_CONTRACT_ID} />, { membership: restrictedTo("contract:read", "partner:read") });
    await screen.findByRole("heading", { level: 1, name: /Empresa B/ });
    expect(screen.queryByRole("button", { name: "Mudar os compradores" })).not.toBeInTheDocument();
  });

  it("changes the buyers in the dialog and sends the whole set", async () => {
    const success = vi.spyOn(notify, "success").mockImplementation(() => 1);
    serve(aSaleContract({ pricing: "fixed", price_per_sack: 6_000, buyers: buyers([]) }));
    const bodies: unknown[] = [];
    server.use(
      http.patch("/contracts/{id}", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(200).json({ data: withBuyers });
      }),
    );
    renderPage(<ContractPage id={SALE_CONTRACT_ID} />);
    await screen.findByRole("heading", { level: 1, name: /Empresa B/ });
    await userEvent.click(screen.getByRole("button", { name: "Mudar os compradores" }));
    const dialog = await screen.findByRole("dialog", { name: "Compradores do contrato" });
    expect(within(dialog).getByText("Nenhum outro comprador.")).toBeInTheDocument();

    await userEvent.click(within(dialog).getByRole("combobox", { name: "Adicionar comprador" }));
    await userEvent.click(await screen.findByRole("option", { name: /^Empresa B Filial 2/ }));
    expect(within(dialog).getByRole("button", { name: "Remover Empresa B Filial 2" })).toBeInTheDocument();
    expect(within(dialog).getByText("1 de 9 outros compradores.")).toBeInTheDocument();
    expect(within(dialog).getAllByRole("status").some((el) => el.textContent === "Empresa B Filial 2 adicionado. 1 de 9.")).toBe(true);

    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(bodies).toEqual([{ additional_buyer_ids: [FILIAL_ID] }]));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Compradores salvos."));
    await waitFor(() => expect(screen.queryByRole("dialog", { name: "Compradores do contrato" })).not.toBeInTheDocument());
  });

  it("closes without a request when nothing changed, and asks before discarding a change", async () => {
    serve(withBuyers);
    const bodies: unknown[] = [];
    server.use(
      http.patch("/contracts/{id}", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(200).json({ data: withBuyers });
      }),
    );
    renderPage(<ContractPage id={SALE_CONTRACT_ID} />);
    await screen.findByRole("heading", { level: 1, name: /Empresa B/ });
    await userEvent.click(screen.getByRole("button", { name: "Mudar os compradores" }));
    const dialog = await screen.findByRole("dialog", { name: "Compradores do contrato" });
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(screen.queryByRole("dialog", { name: "Compradores do contrato" })).not.toBeInTheDocument());
    expect(bodies).toEqual([]);

    await userEvent.click(screen.getByRole("button", { name: "Mudar os compradores" }));
    const again = await screen.findByRole("dialog", { name: "Compradores do contrato" });
    await userEvent.click(within(again).getByRole("button", { name: "Remover Outro Grupo Ltda" }));
    await userEvent.click(within(again).getByRole("button", { name: "Cancelar" }));
    expect(await screen.findByRole("alertdialog", { name: "Descartar as alterações?" })).toBeInTheDocument();
  });

  it("offers a reload when a removed buyer already has deliveries", async () => {
    serve(withBuyers);
    server.use(
      http.patch("/contracts/{id}", ({ response }) =>
        response(422).json(errorBody("contract_buyer_in_use", "Este comprador já tem entregas neste contrato.")),
      ),
    );
    renderPage(<ContractPage id={SALE_CONTRACT_ID} />);
    await screen.findByRole("heading", { level: 1, name: /Empresa B/ });
    await userEvent.click(screen.getByRole("button", { name: "Mudar os compradores" }));
    const dialog = await screen.findByRole("dialog", { name: "Compradores do contrato" });
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover Outro Grupo Ltda" }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar" }));
    expect(await within(dialog).findByText("Este comprador já tem entregas neste contrato.")).toBeInTheDocument();
    await userEvent.click(within(dialog).getByRole("button", { name: "Recarregar compradores" }));
    expect(within(dialog).getByRole("button", { name: "Remover Outro Grupo Ltda" })).toBeInTheDocument();
    expect(within(dialog).queryByText("Este comprador já tem entregas neste contrato.")).not.toBeInTheDocument();
  });

  it("shows an API refusal on the list under the picker", async () => {
    serve(withBuyers);
    server.use(
      http.patch("/contracts/{id}", ({ response }) =>
        response(422).json(errorBody("invalid", "O contrato aceita no máximo 9 compradores além do principal.", "additional_buyer_ids")),
      ),
    );
    renderPage(<ContractPage id={SALE_CONTRACT_ID} />);
    await screen.findByRole("heading", { level: 1, name: /Empresa B/ });
    await userEvent.click(screen.getByRole("button", { name: "Mudar os compradores" }));
    const dialog = await screen.findByRole("dialog", { name: "Compradores do contrato" });
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover Outro Grupo Ltda" }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar" }));
    expect(await within(dialog).findByText("O contrato aceita no máximo 9 compradores além do principal.")).toBeInTheDocument();
  });
  it("asks before discarding when Esc closes a changed list", async () => {
    serve(withBuyers);
    renderPage(<ContractPage id={SALE_CONTRACT_ID} />);
    await screen.findByRole("heading", { level: 1, name: /Empresa B/ });
    await userEvent.click(
      screen.getByRole("button", { name: "Mudar os compradores" }),
    );
    const dialog = await screen.findByRole("dialog", {
      name: "Compradores do contrato",
    });
    await userEvent.click(
      within(dialog).getByRole("button", { name: "Remover Outro Grupo Ltda" }),
    );
    await userEvent.keyboard("{Escape}");
    expect(
      await screen.findByRole("alertdialog", {
        name: "Descartar as alterações?",
      }),
    ).toBeInTheDocument();
    expect(screen.getByText("Compradores do contrato")).toBeInTheDocument();
  });

  it("can't be canceled while it saves", async () => {
    serve(withBuyers);
    let answer: () => void = () => undefined;
    const held = new Promise<void>((resolve) => {
      answer = resolve;
    });
    server.use(
      http.patch("/contracts/{id}", async ({ response }) => {
        await held;
        return response(200).json({ data: withBuyers });
      }),
    );
    renderPage(<ContractPage id={SALE_CONTRACT_ID} />);
    await screen.findByRole("heading", { level: 1, name: /Empresa B/ });
    await userEvent.click(screen.getByRole("button", { name: "Mudar os compradores" }));
    const dialog = await screen.findByRole("dialog", { name: "Compradores do contrato" });
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover Outro Grupo Ltda" }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar" }));

    await waitFor(() => expect(within(dialog).getByRole("button", { name: "Cancelar" })).toBeDisabled());
    await userEvent.keyboard("{Escape}");
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
    expect(dialog).toBeInTheDocument();
    answer();
    await waitFor(() => expect(dialog).not.toBeInTheDocument());
  });

  it("closes on Esc without asking when nothing changed", async () => {
    serve(withBuyers);
    renderPage(<ContractPage id={SALE_CONTRACT_ID} />);
    await screen.findByRole("heading", { level: 1, name: /Empresa B/ });
    await userEvent.click(
      screen.getByRole("button", { name: "Mudar os compradores" }),
    );
    await screen.findByRole("dialog", { name: "Compradores do contrato" });
    await userEvent.keyboard("{Escape}");
    await waitFor(() =>
      expect(
        screen.queryByRole("dialog", { name: "Compradores do contrato" }),
      ).not.toBeInTheDocument(),
    );
  });

  it("shows the removed label for buyers with a null name", async () => {
    const nameless = aSaleContract({
      pricing: "fixed",
      price_per_sack: 6_000,
      additional_buyers_count: 1,
      buyers: [
        { partner_id: BUYER_ID, name: null, document: null, principal: true },
        { partner_id: FILIAL_ID, name: null, document: null, principal: false },
      ],
    });
    serve(nameless);
    renderPage(<ContractPage id={SALE_CONTRACT_ID} />);
    expect((await screen.findAllByText("Parceiro removido")).length).toBeGreaterThan(0);
  });

  it("offers no way to change the buyers on a barter sale", async () => {
    serve({ ...withBuyers, barter: barterOf() });
    renderPage(<ContractPage id={SALE_CONTRACT_ID} />);
    await screen.findByRole("heading", { level: 1, name: /Empresa B/ });
    expect(screen.queryByRole("button", { name: "Mudar os compradores" })).toBeNull();
  });

  it("keeps the buyers removable in the edit form on a barter sale, without the picker", async () => {
    setupContractForm();
    serveContract(() => ({ ...withBuyers, barter: barterOf() }));
    renderPage(<ContractEditPage id={SALE_CONTRACT_ID} />);
    await screen.findByRole("heading", { level: 1, name: /Empresa B/ });
    expect(
      await screen.findByText("A troca ainda não aceita mais de um comprador. Tire a troca para incluir outros compradores."),
    ).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Remover Outro Grupo Ltda" })).toBeInTheDocument();
    expect(screen.queryByRole("combobox", { name: "Adicionar comprador" })).toBeNull();
  });

  it("returns focus to the opening button when the dialog closes", async () => {
    serve(withBuyers);
    renderPage(<ContractPage id={SALE_CONTRACT_ID} />);
    await screen.findByRole("heading", { level: 1, name: /Empresa B/ });
    const opener = screen.getByRole("button", { name: "Mudar os compradores" });
    await userEvent.click(opener);
    await screen.findByRole("dialog", { name: "Compradores do contrato" });
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog", { name: "Compradores do contrato" })).toBeNull());
    await waitFor(() => expect(opener).toHaveFocus());
  });

  it("keeps the edit on a 404 and refetches only the contract", async () => {
    const served = serveContract(() => withBuyers);
    serveFixations(() => []);
    serveContractLinks(() => []);
    serveSales(() => []);
    servePartners(partners);
    server.use(
      http.patch("/contracts/{id}", ({ response }) =>
        response(404).json(errorBody("not_found", "Um comprador adicionado não existe mais.")),
      ),
    );
    renderPage(<ContractPage id={SALE_CONTRACT_ID} />);
    await screen.findByRole("heading", { level: 1, name: /Empresa B/ });
    await userEvent.click(screen.getByRole("button", { name: "Mudar os compradores" }));
    const dialog = await screen.findByRole("dialog", { name: "Compradores do contrato" });
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover Outro Grupo Ltda" }));
    const before = served.queries.length;
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar" }));
    await within(dialog).findByText("Um comprador adicionado não existe mais.");
    await waitFor(() => expect(served.queries.length).toBeGreaterThan(before));
    expect(screen.getByRole("dialog", { name: "Compradores do contrato" })).toBeInTheDocument();
    expect(within(dialog).queryByRole("button", { name: "Remover Outro Grupo Ltda" })).toBeNull();
    expect(within(dialog).getByRole("button", { name: "Remover Empresa B Filial 2" })).toBeInTheDocument();
  });

  it("does not refetch on a 409 until Atualizar, which brings back the saved list", async () => {
    const served = serveContract(() => withBuyers);
    serveFixations(() => []);
    serveContractLinks(() => []);
    serveSales(() => []);
    servePartners(partners);
    server.use(http.patch("/contracts/{id}", ({ response }) => response(409).json(errorBody("conflict", "O contrato mudou."))));
    renderPage(<ContractPage id={SALE_CONTRACT_ID} />);
    await screen.findByRole("heading", { level: 1, name: /Empresa B/ });
    await userEvent.click(screen.getByRole("button", { name: "Mudar os compradores" }));
    const dialog = await screen.findByRole("dialog", { name: "Compradores do contrato" });
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover Outro Grupo Ltda" }));
    const before = served.queries.length;
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar" }));
    await within(dialog).findByText("O contrato mudou.");
    expect(served.queries.length).toBe(before);
    expect(within(dialog).queryByRole("button", { name: "Remover Outro Grupo Ltda" })).toBeNull();
    await userEvent.click(within(dialog).getByRole("button", { name: "Atualizar" }));
    await waitFor(() => expect(served.queries.length).toBeGreaterThan(before));
    expect(await within(dialog).findByRole("button", { name: "Remover Outro Grupo Ltda" })).toBeInTheDocument();
    expect(within(dialog).getByText("A lista foi atualizada.")).toBeInTheDocument();
  });
});

describe("ContractBuyersEditor", () => {
  it("shows Carregando… and a neutral remove name while a partner loads", async () => {
    servePartners(partners);
    server.use(
      http.get("/partners/{id}", async ({ response }) => {
        await new Promise((resolve) => setTimeout(resolve, 600));
        return response(200).json({ data: aPartnerDetail(partners[1]) });
      }),
    );
    renderPage(
      <ContractBuyersEditor
        value={[FILIAL_ID]}
        principal={{ id: BUYER_ID, name: "Empresa B", document: "12345678000195" }}
        onChange={() => undefined}
      />,
    );
    expect(await screen.findByText("Carregando…")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Remover comprador" })).toBeInTheDocument();
    expect(screen.queryByText("Parceiro removido")).toBeNull();
    expect(await screen.findByRole("button", { name: "Remover Empresa B Filial 2" })).toBeInTheDocument();
  });

  it("hands the focus target to the first Remover when the picker is hidden", async () => {
    servePartners(partners);
    let target: HTMLButtonElement | null = null;
    renderPage(
      <ContractBuyersEditor
        value={[FILIAL_ID]}
        known={[{ id: FILIAL_ID, name: "Empresa B Filial 2", document: "12345678000276" }]}
        principal={{ id: BUYER_ID, name: "Empresa B", document: "12345678000195" }}
        onChange={() => undefined}
        canAdd={false}
        pickerRef={(element) => {
          if (element) target = element;
        }}
      />,
    );
    const remove = await screen.findByRole("button", { name: "Remover Empresa B Filial 2" });
    expect(screen.queryByRole("combobox", { name: "Adicionar comprador" })).toBeNull();
    expect(target).toBe(remove);
  });

  it("shows a buyer without document as an empty value, with no root note", async () => {
    servePartners(partners);
    renderPage(
      <ContractBuyersEditor
        value={[FILIAL_ID]}
        known={[{ id: FILIAL_ID, name: "Empresa B Filial 2", document: null }]}
        principal={{ id: BUYER_ID, name: "Empresa B", document: "12345678000195" }}
        onChange={() => undefined}
      />,
    );
    expect(await screen.findByRole("button", { name: "Remover Empresa B Filial 2" })).toBeInTheDocument();
    expect(screen.queryByText(/\d{2}\.\d{3}\.\d{3}/)).toBeNull();
    expect(screen.queryByText("Raiz do CNPJ diferente do comprador principal.")).toBeNull();
  });

  it("picks a partner without document from the list: added, no root note, sent like any other", async () => {
    const semDocumento = aPartner({ id: SEM_DOC_ID, name: "Sem Documento Ltda", document: null });
    servePartners([...partners, semDocumento]);
    const onChange = vi.fn();
    renderPage(
      <ContractBuyersEditor
        value={[]}
        principal={{ id: BUYER_ID, name: "Empresa B", document: "12345678000195" }}
        onChange={onChange}
      />,
    );
    await userEvent.click(await screen.findByRole("combobox", { name: "Adicionar comprador" }));
    await userEvent.click(await screen.findByRole("option", { name: /^Sem Documento Ltda/ }));
    expect(onChange).toHaveBeenCalledWith([SEM_DOC_ID]);
    expect(screen.getAllByRole("status").some((el) => el.textContent === "Sem Documento Ltda adicionado. 1 de 9.")).toBe(true);
  });

  it("keeps the root note for a partner WITH a different CNPJ root beside one without document", async () => {
    renderPage(
      <ContractBuyersEditor
        value={[FILIAL_ID, OUTRO_ID]}
        known={[
          { id: FILIAL_ID, name: "Sem Documento Ltda", document: null },
          { id: OUTRO_ID, name: "Outro Grupo Ltda", document: "98765432000110" },
        ]}
        principal={{ id: BUYER_ID, name: "Empresa B", document: "12345678000195" }}
        onChange={() => undefined}
      />,
    );
    const items = await screen.findAllByRole("listitem");
    const semDocumento = items.find((item) => /Sem Documento/.test(item.textContent ?? ""))!;
    const outro = items.find((item) => /Outro Grupo/.test(item.textContent ?? ""))!;
    expect(semDocumento).not.toHaveTextContent("Raiz do CNPJ diferente");
    expect(outro).toHaveTextContent("98.765.432/0001-10");
    expect(outro).toHaveTextContent("Raiz do CNPJ diferente do comprador principal.");
  });
});
