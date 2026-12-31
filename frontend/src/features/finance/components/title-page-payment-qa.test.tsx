import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { seriousAxeViolations } from "@/test/axe";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { PARTNER_ID, TITLE_ID, aTitle, anInstallment } from "../test/factories";
import { renderPage, serveCategories, servePartners, serveTitle } from "../test/helpers";
import { TitleEditPage } from "./title-form";
import { TitlePage } from "./title-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 6_000 });

const pix = {
  method: "pix",
  pix: { key_type: "phone", key: "+5514999991111" },
  bank_account: null,
  holder: null,
  notes: null,
};

const bank = {
  method: "bank_account",
  pix: null,
  bank_account: { bank_code: "001", branch: "0101", number: "12345-6", kind: "checking" },
  holder: { name: "Maria da Silva", document: "11144477735" },
  notes: "Conta da esposa.",
};

const boleto = { method: "boleto", pix: null, bank_account: null, holder: null, notes: "O boleto chega por e-mail." };

const payable = aTitle({ description: "Compra de Soja em 14/10/2026", partner_name: "João da Silva" });
const monthly = aTitle({
  description: "Funrural retido em 03/2026",
  partner_name: "Receita Federal",
  category_name: "Impostos retidos",
  category_system_key: "withheld_tax",
  origin: "monthly_withholding",
  origin_id: "01960000-0000-7000-8000-0000000004c1",
  amount: 93_900,
  open_amount: 93_900,
  installments: [anInstallment({ due_on: "2026-04-20", amount: 93_900, open: 93_900 })],
});

function section(name: string): HTMLElement {
  const container = screen.getByRole("heading", { level: 2, name }).closest("section");
  if (!container) throw new Error(`no section ${name}`);
  return container;
}

describe("TitlePage: Como pagar, the accounts of each kind", () => {
  beforeEach(() => resetNavigation());

  it("shows the bank, the agency, the account, the kind, and a holder who is not the partner", async () => {
    serveTitle(() => ({ ...payable, partner_payment_account: bank }));
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);
    await screen.findByRole("heading", { level: 2, name: "Como pagar" });
    const block = section("Como pagar");
    expect(within(block).getByText("0101")).toBeInTheDocument();
    expect(within(block).getByText("12345-6")).toBeInTheDocument();
    expect(within(block).getByText("001 · Corrente")).toBeInTheDocument();
    expect(within(block).getByText("Maria da Silva · 111.444.777-35")).toBeInTheDocument();
    expect(within(block).getByText("Conta da esposa.")).toBeInTheDocument();
    expect(within(block).getByRole("button", { name: "Copiar agência" })).toBeInTheDocument();
    expect(within(block).getByRole("button", { name: "Copiar número da conta" })).toBeInTheDocument();
    expect(within(block).queryByRole("button", { name: "Copiar chave PIX" })).not.toBeInTheDocument();
  });

  it("shows a boleto without any copy button", async () => {
    serveTitle(() => ({ ...payable, partner_payment_account: boleto }));
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);
    await screen.findByRole("heading", { level: 2, name: "Como pagar" });
    const block = section("Como pagar");
    expect(within(block).getByText("O boleto chega por e-mail.")).toBeInTheDocument();
    expect(within(block).queryByRole("button", { name: /^Copiar/ })).not.toBeInTheDocument();
  });

  it("copies the PIX key with the keyboard and says so politely", async () => {
    const writeText = vi.fn().mockResolvedValue(undefined);
    Object.defineProperty(navigator, "clipboard", { value: { writeText }, configurable: true });
    serveTitle(() => ({ ...payable, partner_payment_account: pix }));
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);
    const copy = await screen.findByRole("button", { name: "Copiar chave PIX" });
    copy.focus();
    await userEvent.keyboard("{Enter}");
    await waitFor(() => expect(writeText).toHaveBeenCalledWith("+5514999991111"));
    expect(await screen.findByText("Chave PIX copiada.")).toBeInTheDocument();
  });

  it("does not link the partner's accounts without partner:read, and still shows the principal", async () => {
    serveTitle(() => ({ ...payable, partner_payment_account: pix }));
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />, {
      membership: restrictedTo("title:read", "partner_payment_account:read"),
    });
    await screen.findByRole("heading", { level: 2, name: "Como pagar" });
    expect(screen.queryByRole("link", { name: /^Ver as contas para pagamento/ })).not.toBeInTheDocument();
    expect(within(section("Como pagar")).getByText("PIX")).toBeInTheDocument();
  });

  it("draws nothing, and says nothing, when a member who cannot read accounts opens a conta without one", async () => {
    serveTitle(() => payable);
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />, {
      membership: restrictedTo("title:read", "partner:read", "partner_payment_account:create"),
    });
    await screen.findByRole("heading", { level: 2, name: "Parcelas" });
    expect(screen.queryByText(/ainda não tem conta para pagamento/)).not.toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Cadastrar conta para pagamento" })).not.toBeInTheDocument();
  });
});

describe("TitlePage and TitleEditPage: a month's withheld tax", () => {
  beforeEach(() => resetNavigation());

  it("lets the due date of the month's conta be moved by hand while it has no baixa (AC-24)", async () => {
    servePartners([]);
    serveCategories([]);
    serveTitle(() => monthly);
    const bodies: unknown[] = [];
    server.use(
      http.patch("/titles/{id}", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(200).json({ data: { ...monthly, warnings: [] } });
      }),
    );
    renderPage(<TitleEditPage id={TITLE_ID} kind="payable" />);
    const due = await screen.findByRole("textbox", { name: "Vencimento da parcela 1" });
    expect(due).toHaveValue("20/04/2026");
    expect(screen.queryByRole("textbox", { name: "Valor total" })).not.toBeInTheDocument();
    await userEvent.clear(due);
    await userEvent.type(due, "30/04/2026");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toMatchObject({ installments: [{ due_on: "2026-04-30", amount: 93_900 }] });
    expect(router.push).toHaveBeenCalledWith(`/financeiro/contas-a-pagar/${TITLE_ID}`);
  });

  it("offers the edit and the baixa on the month's conta, and no removal", async () => {
    serveTitle(() => monthly);
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);
    await screen.findByRole("heading", { level: 1, name: "Funrural retido em 03/2026" });
    expect(screen.getByRole("link", { name: "Editar" })).toHaveAttribute(
      "href",
      `/financeiro/contas-a-pagar/${TITLE_ID}/editar`,
    );
    expect(screen.getByRole("button", { name: "Dar baixa" })).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Mais ações" }));
    await screen.findByRole("menuitem", { name: "Ver histórico" });
    expect(screen.queryByRole("menuitem", { name: /^Remover/ })).not.toBeInTheDocument();
  });

  it("does not show 'Como pagar' for a conta to the government that has no payment account", async () => {
    serveTitle(() => ({ ...monthly, partner_payment_account: null }));
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);
    await screen.findByRole("heading", { level: 1, name: "Funrural retido em 03/2026" });
    expect(screen.getByText("Receita Federal ainda não tem conta para pagamento.")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Cadastrar conta para pagamento" })).toHaveAttribute(
      "href",
      `/parceiros/${PARTNER_ID}/contas-para-pagamento/nova`,
    );
  });
});

describe("TitlePage: accessibility of Como pagar and the notice", () => {
  beforeEach(() => resetNavigation());

  it("has no serious or critical axe violation with a PIX account, a bank account, and a boleto", async () => {
    for (const account of [pix, bank, boleto]) {
      server.resetHandlers();
      serveTitle(() => ({ ...payable, partner_payment_account: account }));
      const view = renderPage(<TitlePage id={TITLE_ID} kind="payable" />);
      await screen.findByRole("heading", { level: 2, name: "Como pagar" });
      expect(await seriousAxeViolations()).toEqual([]);
      view.unmount();
    }
  });

  it("has no serious or critical axe violation without an account and on the month's conta", async () => {
    serveTitle(() => payable);
    const none = renderPage(<TitlePage id={TITLE_ID} kind="payable" />);
    await screen.findByText("João da Silva ainda não tem conta para pagamento.");
    expect(await seriousAxeViolations()).toEqual([]);
    none.unmount();

    server.resetHandlers();
    serveTitle(() => monthly);
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);
    await screen.findByText(/^Esta é a guia do mês: ela soma o imposto retido/);
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("has no serious or critical axe violation on a phone with the account", async () => {
    const { setViewportWidth } = await import("@/test/match-media");
    setViewportWidth(360);
    serveTitle(() => ({ ...payable, partner_payment_account: bank }));
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);
    await screen.findByRole("heading", { level: 2, name: "Como pagar" });
    expect(await seriousAxeViolations()).toEqual([]);
  });
});
