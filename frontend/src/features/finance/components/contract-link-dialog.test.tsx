import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";

import type { ContractLink } from "../api/contract-links";
import type { Contract } from "../api/contracts";
import {
  CONTRACT_ID,
  HARVEST_ID,
  LINK_ID,
  SALE_CONTRACT_ID,
  SOY_ID,
  WITHOUT_QUANTITY,
  aContract,
  aContractLink,
  aSaleContract,
  sacks,
} from "../test/factories";
import { lastQuery, renderPage, serveContractLinks, serveContracts } from "../test/helpers";
import { ContractLinkDialog, marginPreview } from "./contract-link-dialog";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 40_000 });
configure({ asyncUtilTimeout: 5_000 });

const sale = aSaleContract({ pricing: "fixed", price_per_sack: 6_500, payment_modality: "term", payment_term_days: 30, uncovered: sacks(9_500), covered: sacks(500) });
const producerA = aContract();

function plain(text: string | null | undefined): string {
  return (text ?? "").replace(/ /g, " ");
}

function Harness({
  contract = sale,
  link = null,
  onShowLinks,
}: {
  contract?: Contract;
  link?: ContractLink | null;
  onShowLinks?: () => void;
}) {
  const [open, setOpen] = useState(true);
  return <ContractLinkDialog open={open} onOpenChange={setOpen} contract={contract} link={link} onShowLinks={onShowLinks} />;
}

describe("ContractLinkDialog", () => {
  it("links the only candidate with the largest quantity both have free", async () => {
    const success = vi.spyOn(notify, "success");
    const candidates = serveContracts(() => [producerA]);
    serveContractLinks(() => []);
    const bodies: unknown[] = [];
    server.use(
      http.post("/contract-links", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(201).json({ data: aContractLink() });
      }),
    );
    renderPage(<Harness />);

    const dialog = await screen.findByRole("dialog", { name: "Ligar a contrato de compra" });
    expect(dialog).toHaveAccessibleDescription("Contrato de venda com Empresa B · Soja 2025/26");
    expect(plain(within(dialog).getByText(/^Livre neste contrato/).textContent)).toBe(
      "Livre neste contrato: 9.500,00 sc de 10.000,00 sc.",
    );
    const picker = await within(dialog).findByRole("combobox", { name: "Contrato de compra" });
    await waitFor(() => expect(picker).toHaveTextContent("Contrato de compra · Produtor A"));
    expect(picker).toHaveAccessibleDescription(/Livre no contrato de compra: 500,00\ssc\./);
    const quantity = within(dialog).getByRole("textbox", { name: "Quantidade ligada" });
    await waitFor(() => expect(quantity).toHaveValue("500,00"));
    await waitFor(() => expect(quantity).toHaveFocus());
    expect(plain(within(dialog).getAllByText(/^Margem bruta prevista/)[0]?.textContent)).toBe(
      "Margem bruta prevista: R$ 5,00 por saca, R$ 2.500,00 no total.",
    );
    expect(
      within(dialog).getByText("A ligação é só de planejamento: não muda estoque, compras, vendas nem contas."),
    ).toBeInTheDocument();
    expect(within(dialog).getByText("Diferença entre o preço de venda e o preço médio de compra. Não desconta frete, secagem, impostos, comissões nem o custo do prazo de pagamento.")).toBeInTheDocument();
    const query = lastQuery(candidates);
    expect(query.get("kind")).toBe("purchase");
    expect(query.get("product_id")).toBe(SOY_ID);
    expect(query.get("harvest_id")).toBe(HARVEST_ID);
    expect(query.get("status")).toBe("open");

    await userEvent.click(within(dialog).getByRole("button", { name: "Ligar contratos" }));
    await waitFor(() =>
      expect(bodies).toEqual([
        { sale_contract_id: SALE_CONTRACT_ID, purchase_contract_id: CONTRACT_ID, quantity: sacks(500) },
      ]),
    );
    expect(success).toHaveBeenCalledWith("Contratos ligados.");
  });

  it("keeps the person in the quantity when the contracts arrive", async () => {
    serveContracts(() => [producerA, aContract({ id: "other", partner_name: "Produtor B" })]);
    serveContractLinks(() => []);
    const loaded = Promise.withResolvers<void>();
    server.use(http.get("/contracts", () => loaded.promise));
    renderPage(<Harness />);
    const dialog = await screen.findByRole("dialog", { name: "Ligar a contrato de compra" });
    const quantity = within(dialog).getByRole("textbox", { name: "Quantidade ligada" });
    await userEvent.type(quantity, "30");
    loaded.resolve();
    expect(await within(dialog).findByRole("combobox", { name: "Contrato de compra" })).toBeInTheDocument();
    expect(quantity).toHaveFocus();
  });

  it("leaves out what is already linked or full and offers to register a contract", async () => {
    serveContracts(() => [producerA, aContract({ id: "full", partner_name: "Cheio", uncovered: 0 })]);
    serveContractLinks(() => [aContractLink()]);
    renderPage(<Harness />);
    const dialog = await screen.findByRole("dialog", { name: "Ligar a contrato de compra" });
    expect(
      await within(dialog).findByText("Nenhum contrato aberto de Soja na safra Soja 2025/26 com quantidade livre."),
    ).toBeInTheDocument();
    expect(within(dialog).getByRole("link", { name: "Cadastrar contrato" })).toHaveAttribute(
      "href",
      `/comercial/contratos/novo?tipo=purchase&produto=${SOY_ID}&safra=${HARVEST_ID}`,
    );
    expect(within(dialog).getByRole("button", { name: "Ligar contratos" })).toBeDisabled();
  });

  it("changes the quantity of a link within its limits, and saves nothing when unchanged", async () => {
    const success = vi.spyOn(notify, "success");
    const patches: unknown[] = [];
    server.use(
      http.patch("/contract-links/{id}", async ({ request, response }) => {
        patches.push(await request.json());
        return response(200).json({ data: aContractLink() });
      }),
    );
    renderPage(<Harness link={aContractLink()} />);
    const dialog = await screen.findByRole("dialog", { name: "Alterar a quantidade da ligação" });
    expect(within(dialog).getByText("Contrato de venda")).toBeInTheDocument();
    expect(within(dialog).getByText("Produtor A")).toBeInTheDocument();
    const quantity = within(dialog).getByRole("textbox", { name: "Quantidade ligada" });
    await waitFor(() => expect(quantity).toHaveFocus());

    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Alterações salvas."));
    expect(patches).toEqual([]);
  });

  it("refuses more than the other contract has free and patches a smaller quantity", async () => {
    const patches: unknown[] = [];
    server.use(
      http.patch("/contract-links/{id}", async ({ params, request, response }) => {
        patches.push({ id: params.id, body: await request.json() });
        return response(200).json({ data: aContractLink() });
      }),
    );
    renderPage(<Harness link={aContractLink()} />);
    const dialog = await screen.findByRole("dialog", { name: "Alterar a quantidade da ligação" });
    const quantity = within(dialog).getByRole("textbox", { name: "Quantidade ligada" });
    await userEvent.clear(quantity);
    await userEvent.type(quantity, "501");
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar" }));
    expect(plain((await within(dialog).findByText(/^Passa do que o outro contrato/)).textContent)).toBe(
      "Passa do que o outro contrato ainda tem livre: 500,00 sc.",
    );
    await userEvent.clear(quantity);
    await userEvent.type(quantity, "300");
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(patches).toEqual([{ id: LINK_ID, body: { quantity: sacks(300) } }]));
  });

  it("shows the API's refusals of a link", async () => {
    const showLinks = vi.fn();
    serveContracts(() => [producerA]);
    serveContractLinks(() => []);
    let call = 0;
    server.use(
      http.post("/contract-links", ({ response }) => {
        call += 1;
        if (call === 1) {
          return response(422).json(
            errorBody("link_exceeds_contract", "A quantidade ligada passa do que o contrato ainda tem livre."),
          );
        }
        if (call === 2) {
          return response(422).json(
            errorBody("contracts_not_linkable", "Só é possível ligar contratos abertos do mesmo produto e da mesma safra."),
          );
        }
        return response(409).json(
          errorBody("contract_link_exists", "Esses contratos já estão ligados. Altere a quantidade da ligação."),
        );
      }),
    );
    renderPage(<Harness onShowLinks={showLinks} />);
    const dialog = await screen.findByRole("dialog", { name: "Ligar a contrato de compra" });
    const quantity = within(dialog).getByRole("textbox", { name: "Quantidade ligada" });
    await waitFor(() => expect(quantity).toHaveValue("500,00"));
    const submit = within(dialog).getByRole("button", { name: "Ligar contratos" });

    await userEvent.click(submit);
    expect(await within(dialog).findByText("A quantidade ligada passa do que o contrato ainda tem livre.")).toBeInTheDocument();
    expect(plain(within(dialog).getByText(/^Livre: /).textContent)).toBe("Livre: 500,00 sc.");

    await userEvent.click(submit);
    const notLinkable = await within(dialog).findByText(
      "Só é possível ligar contratos abertos do mesmo produto e da mesma safra.",
    );
    expect(within(notLinkable.closest<HTMLElement>("[role=alert]") ?? dialog).getByRole("button", { name: "Atualizar" })).toBeInTheDocument();

    await userEvent.click(within(dialog).getByRole("button", { name: "Ligar contratos" }));
    const exists = await within(dialog).findByText("Esses contratos já estão ligados. Altere a quantidade da ligação.");
    await userEvent.click(within(exists.closest<HTMLElement>("[role=alert]") ?? dialog).getByRole("button", { name: "Ver ligações" }));
    expect(showLinks).toHaveBeenCalled();
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  });

  it("does not offer a contract without a quantity (#149 AC-10)", async () => {
    serveContracts(() => [producerA, { ...producerA, id: "by-value", partner_name: "Produtor V", ...WITHOUT_QUANTITY }]);
    serveContractLinks(() => []);
    renderPage(<Harness contract={sale} />);
    const dialog = await screen.findByRole("dialog", { name: "Ligar a contrato de compra" });
    const picker = await within(dialog).findByRole("combobox", { name: "Contrato de compra" });
    await waitFor(() => expect(picker).toHaveTextContent("Contrato de compra · Produtor A"));
    await userEvent.click(picker);
    expect(await screen.findAllByRole("option")).toHaveLength(1);
  });

  it("suggests no quantity for a contract without one", async () => {
    serveContracts(() => [producerA]);
    serveContractLinks(() => []);
    renderPage(<Harness contract={{ ...sale, ...WITHOUT_QUANTITY }} />);
    const dialog = await screen.findByRole("dialog", { name: "Ligar a contrato de compra" });
    const picker = await within(dialog).findByRole("combobox", { name: "Contrato de compra" });
    await waitFor(() => expect(picker).toHaveTextContent("Contrato de compra · Produtor A"));
    expect(within(dialog).getByText("Livre neste contrato: —.")).toBeInTheDocument();
    expect(within(dialog).getByRole("textbox", { name: "Quantidade ligada" })).toHaveValue("");
    expect(within(dialog).queryByRole("button", { name: /^Usar o máximo/ })).not.toBeInTheDocument();
  });

  it("waits for both prices before previewing the margin", () => {
    expect(marginPreview("sale", { pricing: "to_be_fixed", price: null }, { pricing: "fixed", price: 6_000 }, 1).text).toBe(
      "A margem aparece quando os dois lados tiverem preço.",
    );
    const negative = marginPreview("purchase", { pricing: "fixed", price: 7_000 }, { pricing: "fixed", price: 6_500 }, sacks(100));
    expect(plain(negative.text)).toBe("Margem bruta prevista: −R$ 5,00 por saca, −R$ 500,00 no total.");
    expect(negative.negative).toBe(true);
  });
});
