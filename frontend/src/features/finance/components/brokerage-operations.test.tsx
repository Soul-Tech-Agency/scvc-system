import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { restrictedTo } from "@/test/render";

import {
  BROKERAGE_ID,
  CONTRACT_ID,
  EXPENSE_ID,
  PURCHASE_ID,
  SALE_CONTRACT_ID,
  SALE_ID,
  TITLE_ID,
  aCategory,
  aCommission,
  aPurchase,
  aSale,
  aTitle,
} from "../test/factories";
import {
  lastQuery,
  renderPage,
  serveCategories,
  serveCommissions,
  serveContract,
  serveNoInvoices,
  servePartners,
  servePurchase,
  servePurchases,
  serveSale,
  serveTitle,
} from "../test/helpers";
import { PurchasePage } from "./purchase-page";
import { PurchasesPage } from "./purchases-page";
import { SalePage } from "./sale-page";
import { TitleEditPage } from "./title-form";
import { TitlePage } from "./title-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 40_000 });
configure({ asyncUtilTimeout: 5_000 });

function plain(element: Element | null | undefined): string {
  return (element?.textContent ?? "").replace(/ /g, " ");
}

const numberedPurchase = aPurchase({
  contract_number: "012/2026",
  commission: { id: "c1", value: 5_000, status: "earned" },
});

describe("a purchase and a sale of a contract with a broker", () => {
  it("names the contract by its number and shows the broker's commission", async () => {
    serveNoInvoices();
    servePurchase(() => numberedPurchase);
    renderPage(<PurchasePage id={PURCHASE_ID} />);
    await screen.findByRole("heading", { level: 1, name: "Compra de Soja" });
    expect(screen.getByRole("link", { name: /^Contrato de compra 012\/2026 · Produtor A/ })).toHaveAttribute(
      "href",
      `/comercial/contratos/${CONTRACT_ID}`,
    );
    const row = screen.getByText("Comissão do corretor").parentElement;
    expect(plain(row)).toContain("R$ 50,00 · Ganha");
    expect(within(row as HTMLElement).getByRole("link", { name: "Ver as comissões deste contrato" })).toHaveAttribute(
      "href",
      `/financeiro/comissoes?contrato=${CONTRACT_ID}&periodo=todos`,
    );
  });

  it("leaves the commission out when the API sends none", async () => {
    serveNoInvoices();
    servePurchase(() => aPurchase());
    renderPage(<PurchasePage id={PURCHASE_ID} />);
    await screen.findByRole("heading", { level: 1, name: "Compra de Soja" });
    expect(screen.queryByText("Comissão do corretor")).not.toBeInTheDocument();
  });

  it("says a sale's commission waits for the price", async () => {
    serveNoInvoices();
    serveSale(() => aSale({ contract_number: "004/2026", commission: { id: "c2", value: null, status: "pending" } }));
    renderPage(<SalePage id={SALE_ID} />);
    await screen.findByRole("heading", { level: 1, name: /^Venda de Soja/ });
    expect(screen.getByRole("link", { name: /^Contrato de venda 004\/2026 · Empresa B/ })).toHaveAttribute(
      "href",
      `/comercial/contratos/${SALE_CONTRACT_ID}`,
    );
    expect(plain(screen.getByText("Comissão do corretor").parentElement)).toContain("Aguardando o preço");
  });

  it("lists a purchase of a fixed-price contract by the contract's number and names the chip by it", async () => {
    servePurchases(() => [numberedPurchase]);
    serveContract(() => null);
    renderPage(<PurchasesPage />, { searchParams: `?contrato=${CONTRACT_ID}` });
    await screen.findByRole("table");
    expect(screen.getAllByText("Contrato 012/2026").length).toBeGreaterThan(0);
    expect(screen.getByRole("button", { name: "Só deste contrato: 012/2026 (remover filtro)" })).toBeInTheDocument();
  });
});

const brokerTitle = aTitle({
  description: "Comissão de corretagem: contrato de venda de Soja (Soja 2025/26)",
  origin: "brokerage",
  origin_id: BROKERAGE_ID,
  origin_status: null,
});

describe("the conta of a broker", () => {
  it("explains where it comes from and links to its commissions", async () => {
    serveTitle(() => brokerTitle);
    const commissions = serveCommissions(() => [aCommission({ contract_id: SALE_CONTRACT_ID })]);
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);
    await screen.findByRole("heading", { level: 1, name: brokerTitle.description });
    expect(
      screen.getByText(
        "Esta conta soma as comissões do corretor neste contrato. Ela cresce a cada entrega do contrato e diminui se uma entrega for desfeita.",
      ),
    ).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ver as comissões" })).toHaveAttribute(
      "href",
      `/financeiro/comissoes?corretagem=${BROKERAGE_ID}&periodo=todos`,
    );
    expect(screen.getByRole("link", { name: "Comissão de corretagem" })).toHaveAttribute(
      "href",
      `/financeiro/comissoes?corretagem=${BROKERAGE_ID}&periodo=todos`,
    );
    await userEvent.click(screen.getByRole("button", { name: "Mais ações" }));
    await screen.findByRole("menuitem", { name: "Ver histórico" });
    expect(screen.queryByRole("menuitem", { name: /Remover/ })).not.toBeInTheDocument();
    await userEvent.keyboard("{Escape}");

    expect(screen.getByText("A data desta conta vem do contrato.")).toBeInTheDocument();
    expect(await screen.findByRole("link", { name: "Ver o contrato" })).toHaveAttribute(
      "href",
      `/comercial/contratos/${SALE_CONTRACT_ID}`,
    );
    expect(lastQuery(commissions).get("brokerage_id")).toBe(BROKERAGE_ID);
  });

  it.each([[["title:read"]], [["title:read", "contract:read"]], [["title:read", "commission:read"]]])(
    "says the date comes from the contract without its link for a member with %j",
    async (permissions) => {
      serveTitle(() => brokerTitle);
      const commissions = serveCommissions(() => [aCommission()]);
      renderPage(<TitlePage id={TITLE_ID} kind="payable" />, { membership: restrictedTo(...permissions) });
      expect(await screen.findByText("A data desta conta vem do contrato.")).toBeInTheDocument();
      expect(screen.queryByRole("link", { name: "Ver o contrato" })).not.toBeInTheDocument();
      expect(commissions.queries).toHaveLength(0);
    },
  );

  it("names the origin without a link for a member without commission:read", async () => {
    serveTitle(() => brokerTitle);
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />, { membership: restrictedTo("title:read") });
    await screen.findByRole("heading", { level: 1, name: brokerTitle.description });
    expect(screen.queryByRole("link", { name: "Ver as comissões" })).not.toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Comissão de corretagem" })).not.toBeInTheDocument();
  });

  it("keeps its parcelas in the edit form, whose date comes from the contract", async () => {
    serveTitle(() => brokerTitle);
    serveCommissions(() => [aCommission({ contract_id: SALE_CONTRACT_ID })]);
    servePartners([]);
    serveCategories([aCategory({ id: EXPENSE_ID })]);
    renderPage(<TitleEditPage id={TITLE_ID} kind="payable" />);
    expect(
      await screen.findByText("A data desta conta vem do contrato. Mude a data de pagamento do corretor no contrato."),
    ).toBeInTheDocument();
    expect(await screen.findByRole("link", { name: "Ver o contrato" })).toHaveAttribute(
      "href",
      `/comercial/contratos/${SALE_CONTRACT_ID}`,
    );
    await waitFor(() => expect(screen.queryByRole("textbox", { name: /Vencimento da parcela/ })).not.toBeInTheDocument());
  });
});
