import { configure, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { aPartner } from "@/test/factories";
import { setViewportWidth } from "@/test/match-media";
import { restrictedTo } from "@/test/render";

import { PARTNER_ID, TITLE_ID, aCategory, aTitle } from "../test/factories";
import { renderPage, serveCategories, servePartners, serveTitle, serveTitles } from "../test/helpers";
import { TitleEditPage, generatedNotice } from "./title-form";
import { TitlePage } from "./title-page";
import { TitlesPage } from "./titles-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const pix = {
  method: "pix",
  pix: { key_type: "phone", key: "+5514999991111" },
  bank_account: null,
  holder: null,
  notes: null,
};

const payable = aTitle({ description: "Compra de Soja em 14/10/2026", partner_name: "João da Silva" });

const monthly = aTitle({
  description: "Funrural retido em 03/2026",
  partner_name: "Receita Federal",
  category_name: "Impostos retidos",
  category_system_key: "withheld_tax",
  origin: "monthly_withholding",
  origin_id: "01960000-0000-7000-8000-0000000004c1",
});

function section(name: string): HTMLElement {
  const heading = screen.getByRole("heading", { level: 2, name });
  const container = heading.closest("section");
  if (!container) throw new Error(`no section ${name}`);
  return container;
}

describe("TitlePage: Como pagar (partner-payment-accounts AC-14)", () => {
  it("shows the partner's principal account between the conta and the parcelas", async () => {
    serveTitle(() => ({ ...payable, partner_payment_account: pix }));
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);
    await screen.findByRole("heading", { level: 2, name: "Como pagar" });
    const headings = screen.getAllByRole("heading", { level: 2 }).map((heading) => heading.textContent);
    expect(headings.slice(0, 3)).toEqual(["A conta", "Como pagar", "Parcelas"]);
    const block = section("Como pagar");
    expect(within(block).getByText("Principal")).toBeInTheDocument();
    expect(within(block).getByText("PIX")).toBeInTheDocument();
    expect(within(block).getByText("O próprio João da Silva")).toBeInTheDocument();
    expect(within(block).getByRole("button", { name: "Copiar chave PIX" })).toBeInTheDocument();
    expect(within(block).getByRole("link", { name: "Ver as contas para pagamento de João da Silva" })).toHaveAttribute(
      "href",
      `/parceiros/${PARTNER_ID}/contas-para-pagamento`,
    );
  });

  it("says the partner has no account yet and leads to register one (Q119)", async () => {
    serveTitle(() => payable);
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);
    await screen.findByRole("heading", { level: 2, name: "Como pagar" });
    const block = section("Como pagar");
    expect(within(block).getByText("João da Silva ainda não tem conta para pagamento.")).toBeInTheDocument();
    expect(within(block).getByRole("link", { name: "Cadastrar conta para pagamento" })).toHaveAttribute(
      "href",
      `/parceiros/${PARTNER_ID}/contas-para-pagamento/nova`,
    );
  });

  it("leaves the link to register out for a member who can only read the accounts", async () => {
    serveTitle(() => payable);
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />, {
      membership: restrictedTo("title:read", "partner_payment_account:read"),
    });
    expect(await screen.findByText("João da Silva ainda não tem conta para pagamento.")).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Cadastrar conta para pagamento" })).not.toBeInTheDocument();
  });

  it("draws nothing for a member who cannot read the accounts", async () => {
    serveTitle(() => payable);
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />, { membership: restrictedTo("title:read") });
    await screen.findByRole("heading", { level: 2, name: "Parcelas" });
    expect(screen.queryByRole("heading", { name: "Como pagar" })).not.toBeInTheDocument();
    expect(screen.queryByText(/conta para pagamento/)).not.toBeInTheDocument();
  });

  it("draws nothing on a conta a receber or when the partner is gone", async () => {
    serveTitle(() => ({ ...payable, kind: "receivable" }));
    const { unmount } = renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    await screen.findByRole("heading", { level: 2, name: "Parcelas" });
    expect(screen.queryByRole("heading", { name: "Como pagar" })).not.toBeInTheDocument();
    unmount();
    serveTitle(() => ({ ...payable, partner_name: null }));
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);
    await screen.findByRole("heading", { level: 2, name: "Parcelas" });
    expect(screen.queryByRole("heading", { name: "Como pagar" })).not.toBeInTheDocument();
  });

  it("puts each copy button under its value on a phone", async () => {
    setViewportWidth(360);
    serveTitle(() => ({ ...payable, partner_payment_account: pix }));
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);
    expect(await screen.findByRole("button", { name: "Copiar chave PIX" })).toHaveClass("max-md:w-full");
  });
});

describe("TitlePage: a month's withheld tax (AC-19, AC-24)", () => {
  it("explains that the conta grows with each purchase and leads to the withholdings", async () => {
    serveTitle(() => monthly);
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);
    expect(
      await screen.findByText(
        "Esta é a guia do mês: ela soma o imposto retido nas compras do mês. Cresce a cada compra e diminui se uma compra for desfeita antes de o mês ser pago. Se ela já foi paga e cresceu, o que falta é o que ainda se deve.",
      ),
    ).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ver os impostos retidos" })).toHaveAttribute(
      "href",
      "/financeiro/impostos-retidos",
    );
    expect(screen.getByText("O vencimento pode ser mudado à mão enquanto não houver baixa.")).toBeInTheDocument();
    const about = section("A conta");
    expect(within(about).getByText("Imposto retido")).toBeInTheDocument();
    expect(within(about).queryByRole("link", { name: "Imposto retido" })).not.toBeInTheDocument();
    expect(within(about).getByText("Do sistema")).toBeInTheDocument();

    await userEvent.click(screen.getByRole("button", { name: "Mais ações" }));
    const menu = await screen.findByRole("menu");
    expect(within(menu).queryByRole("menuitem", { name: /Remover/ })).not.toBeInTheDocument();
  });

  it("leaves the link out for a member who cannot read purchases", async () => {
    serveTitle(() => monthly);
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />, { membership: restrictedTo("title:read") });
    expect(await screen.findByText(/^Esta é a guia do mês: ela soma o imposto retido/)).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Ver os impostos retidos" })).not.toBeInTheDocument();
  });

  it("says how many purchases of the guide wait for a note, and leads to them (missing notes AC-5)", async () => {
    serveTitle(() => ({ ...monthly, waiting_for_note: { purchases_count: 3, amount: 58_680 } }));
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);
    expect(
      await screen.findByText("3 compras desta guia estão à espera de nota (R$ 586,80). Confira antes de pagar."),
    ).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ver as compras" })).toHaveAttribute(
      "href",
      `/financeiro/impostos-retidos?nota_guia=${TITLE_ID}#compras-a-espera-de-nota`,
    );
    expect(screen.getByRole("button", { name: "Dar baixa" })).toBeEnabled();
  });

  it("says it of a paid guide without asking to check before paying", async () => {
    serveTitle(() => ({ ...monthly, status: "settled", waiting_for_note: { purchases_count: 1, amount: 32_600 } }));
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);
    expect(await screen.findByText("1 compra desta guia está à espera de nota (R$ 326,00).")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ver as compras" })).toHaveAttribute(
      "href",
      `/financeiro/impostos-retidos?nota_guias=pagas&nota_guia=${TITLE_ID}#compras-a-espera-de-nota`,
    );
  });

  it("says it without the way to the purchases to a member who cannot read them, and nothing when none waits", async () => {
    serveTitle(() => ({ ...monthly, waiting_for_note: { purchases_count: 3, amount: 58_680 } }));
    const waiting = renderPage(<TitlePage id={TITLE_ID} kind="payable" />, { membership: restrictedTo("title:read") });
    expect(await screen.findByText(/à espera de nota/)).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Ver as compras" })).not.toBeInTheDocument();
    waiting.unmount();

    serveTitle(() => monthly);
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);
    expect(await screen.findByText(/^Esta é a guia do mês: ela soma o imposto retido/)).toBeInTheDocument();
    expect(screen.queryByText(/à espera de nota/)).not.toBeInTheDocument();
  });
});

describe("TitleEditPage: a month's withheld tax", () => {
  it("says the total follows the month's purchases", async () => {
    servePartners([aPartner({ id: PARTNER_ID, name: "Receita Federal" })]);
    serveCategories([aCategory({ name: "Impostos retidos", system_key: "withheld_tax" })]);
    serveTitle(() => monthly);
    renderPage(<TitleEditPage id={TITLE_ID} kind="payable" />);
    expect(
      await screen.findByText(
        "Esta é a guia do mês: ela soma os impostos retidos nas compras do mês. O valor muda quando uma compra do mês muda. Você pode mudar a descrição, a categoria e a divisão em parcelas.",
      ),
    ).toBeInTheDocument();
    expect(screen.queryByText(/O valor total é o da operação/)).not.toBeInTheDocument();
    expect(screen.queryByRole("textbox", { name: "Valor total" })).not.toBeInTheDocument();
  });

  it("keeps the generic sentence for the other generated contas", () => {
    expect(generatedNotice("purchase")).toBe(
      "Esta conta vem de uma compra. O valor total é o da operação e não muda. Você pode mudar a descrição, a categoria e a divisão em parcelas.",
    );
  });
});

describe("TitlesPage: a month's withheld tax", () => {
  it("shows its origin as plain text and why it cannot be removed", async () => {
    serveTitles(() => [monthly]);
    renderPage(<TitlesPage kind="payable" />);
    const table = await screen.findByRole("table");
    const row = within(table).getAllByRole("row")[1];
    expect(within(row).getAllByText("Imposto retido").length).toBeGreaterThan(0);
    expect(within(row).queryByRole("link", { name: "Imposto retido" })).not.toBeInTheDocument();
    await userEvent.click(within(row).getByRole("button", { name: "Ações da conta Funrural retido em 03/2026" }));
    const menu = await screen.findByRole("menu");
    expect(within(menu).getByText("Vem dos impostos retidos.")).toBeInTheDocument();
    expect(within(menu).queryByRole("menuitem", { name: "Ver origem" })).not.toBeInTheDocument();
  });
});
