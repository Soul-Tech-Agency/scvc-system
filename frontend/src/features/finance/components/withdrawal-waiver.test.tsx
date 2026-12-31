import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { setViewportWidth } from "@/test/match-media";
import { restrictedTo } from "@/test/render";

import { TITLE_ID, WITHDRAWAL_ID, aWithdrawal, sacks, someSettings } from "../test/factories";
import { renderPage, serveWithdrawal, serveWithdrawals } from "../test/helpers";
import { WithdrawalPage } from "./withdrawal-page";
import { WithdrawalsPage } from "./withdrawals-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);
vi.setConfig({ testTimeout: 40_000 });

const CONTRACT_A = "01960000-0000-7000-8000-0000000000e1";
const CONTRACT_B = "01960000-0000-7000-8000-0000000000e9";

function plain(text: string | null): string {
  return (text ?? "").replace(/\s/g, " ");
}

function serveSettings() {
  server.use(
    http.get("/finance/settings", ({ response }) => response(200).json({ data: someSettings({ drying_cleaning_fee_per_sack: 300 }) })),
  );
}

const fully = aWithdrawal({
  quantity: sacks(70),
  waived_quantity: sacks(70),
  charged_quantity: 0,
  charge: { fee_per_sack: 300, value: 0 },
  title_id: null,
  waiver_allocations: [
    { id: "a1", service_contract_id: CONTRACT_A, number: "001/2026", position: 1, quantity: sacks(40) },
    { id: "a2", service_contract_id: CONTRACT_B, number: "002/2026", position: 2, quantity: sacks(30) },
  ],
});

const partly = aWithdrawal({
  quantity: sacks(300),
  waived_quantity: sacks(100),
  charged_quantity: sacks(200),
  charge: { fee_per_sack: 300, value: 60_000 },
  title_amount: 60_000,
  waiver_allocations: [{ id: "a1", service_contract_id: CONTRACT_A, number: "001/2026", position: 1, quantity: sacks(100) }],
});

const beyond = aWithdrawal({
  producer_name: "Ana",
  quantity: sacks(500),
  charged_quantity: sacks(400),
  uncovered_quantity: sacks(100),
  charge: { fee_per_sack: 200, value: 80_000 },
  title_amount: 80_000,
});

const neverHis = aWithdrawal({
  id: "01960000-0000-7000-8000-0000000003fa",
  quantity: sacks(100),
  charged_quantity: 0,
  uncovered_quantity: sacks(100),
  charge: { fee_per_sack: 0, value: 0 },
  title_id: null,
});

const charged = aWithdrawal({ ...neverHis, charge: { fee_per_sack: 250, value: 25_000 }, title_id: TITLE_ID, title_amount: 25_000 });

describe("A retirada isenta pelo contrato de serviço", () => {
  it("shows the fully waived status with one line per contract and no Definir taxa", async () => {
    serveSettings();
    serveWithdrawal(() => fully);
    renderPage(<WithdrawalPage id={WITHDRAWAL_ID} />);
    expect(await screen.findByRole("heading", { level: 2, name: /Isenta pelo contrato de serviço/ })).toBeInTheDocument();
    expect(plain(screen.getByText(/^A taxa de secagem e limpeza não foi cobrada/).textContent)).toBe(
      "A taxa de secagem e limpeza não foi cobrada: as 70,00 sc saíram dentro do saldo de isenção do contrato de serviço 001/2026, 002/2026.",
    );
    expect(screen.getByRole("link", { name: "contrato 001/2026" })).toHaveAttribute("href", `/comercial/contratos/servico/${CONTRACT_A}`);
    expect(screen.getByRole("link", { name: "contrato 002/2026" })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ver o contrato" })).toHaveAttribute("href", `/comercial/contratos/servico/${CONTRACT_A}`);
    expect(screen.queryByRole("button", { name: "Definir taxa" })).not.toBeInTheDocument();
  });

  it("says the fee applies to the charged part", async () => {
    serveSettings();
    serveWithdrawal(() => partly);
    renderPage(<WithdrawalPage id={WITHDRAWAL_ID} />);
    expect(plain((await screen.findByText(/^A retirada está registrada/)).textContent)).toBe(
      "A retirada está registrada: R$ 600,00 a receber de João da Silva, com a taxa de R$ 3,00 por saca sobre 200,00 sc. 100,00 sc saíram com isenção do contrato de serviço 001/2026.",
    );
    expect(screen.getByText("Cobrada")).toBeInTheDocument();
  });

  it("shows only the quantity without service_contract:read", async () => {
    serveSettings();
    serveWithdrawal(() => ({ ...partly, waiver_allocations: null }));
    renderPage(<WithdrawalPage id={WITHDRAWAL_ID} />, { membership: restrictedTo("withdrawal:read") });
    expect(await screen.findByText(/por contrato de serviço$/)).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: /contrato 001\/2026/ })).not.toBeInTheDocument();
  });

  it("leaves out Ver o contrato when the contract number did not come", async () => {
    serveSettings();
    serveWithdrawal(() => ({ ...fully, waiver_allocations: null }));
    renderPage(<WithdrawalPage id={WITHDRAWAL_ID} />, { membership: restrictedTo("withdrawal:read") });
    expect(await screen.findByRole("heading", { level: 2, name: /Isenta pelo contrato de serviço/ })).toBeInTheDocument();
    expect(plain(screen.getByText(/^A taxa de secagem e limpeza não foi cobrada/).textContent)).toMatch(/de um contrato de serviço\.$/);
    expect(screen.queryByRole("link", { name: "Ver o contrato" })).not.toBeInTheDocument();
  });

  it("values only the charged sacas in Definir taxa", async () => {
    const user = userEvent.setup();
    serveSettings();
    serveWithdrawal(() => partly);
    renderPage(<WithdrawalPage id={WITHDRAWAL_ID} />);
    const [define] = await screen.findAllByRole("button", { name: "Definir taxa" });
    await user.click(define as HTMLElement);
    const [line] = await screen.findAllByText(/^Valor: /);
    expect(plain(line?.textContent ?? null)).toBe("Valor: 200,00 sc × R$ 3,00 = R$ 600,00.");
    expect(plain(screen.getByText(/saíram com isenção e não entram no valor/).textContent)).toBe(
      "100,00 sc saíram com isenção e não entram no valor.",
    );
    expect(screen.queryByText(/^A conta a receber (muda|de) /)).not.toBeInTheDocument();
  });

  it("marks the list rows waived whole or in part", async () => {
    serveSettings();
    serveWithdrawals(() => [fully, { ...partly, id: "01960000-0000-7000-8000-0000000003f9" }]);
    renderPage(<WithdrawalsPage />);
    expect((await screen.findAllByText("Isenta pelo contrato")).length).toBeGreaterThan(0);
    expect(screen.getAllByText("Isenção parcial").length).toBeGreaterThan(0);
    expect(screen.getAllByText((_, element) => plain(element?.textContent ?? null) === "100,00 sc isentas").length).toBeGreaterThan(0);
  });
});

describe("A conta de uma carga dividida entre duas safras", () => {
  const secondPart = aWithdrawal({
    quantity: 100_000,
    charge: { fee_per_sack: 250, value: 416 },
    title_amount: 416,
  });

  async function openFee(withdrawal: typeof secondPart) {
    const user = userEvent.setup();
    serveSettings();
    serveWithdrawal(() => withdrawal);
    renderPage(<WithdrawalPage id={withdrawal.id} />);
    const [define] = await screen.findAllByRole("button", { name: "Definir taxa" });
    await user.click(define as HTMLElement);
    const dialog = await screen.findByRole("dialog");
    const line = (start: RegExp) => {
      const shown = within(dialog).queryByText(start, { ignore: "[role=status]" });
      return shown && plain(shown.textContent);
    };
    const type = async (fee: string) => {
      const field = within(dialog).getByRole("textbox", { name: "Taxa de secagem e limpeza" });
      await user.clear(field);
      await user.type(field, fee);
    };
    return { line, type };
  }

  it("announces no change of one cent with the fee it already has, and shows the value of the conta", async () => {
    const { line, type } = await openFee(secondPart);
    expect(line(/^Valor: /)).toBe("Valor: R$ 4,16. A conta a receber vence em 14/10/2026.");
    expect(line(/^A conta a receber/)).toBeNull();

    await type("260");
    expect(line(/^Valor: /)).toBe("Valor: cerca de R$ 4,33. A conta a receber vence em 14/10/2026.");
    expect(line(/^A conta a receber/)).toBe("A conta a receber muda de R$ 4,16 para cerca de R$ 4,33.");

    await type("250");
    expect(line(/^Valor: /)).toBe("Valor: R$ 4,16. A conta a receber vence em 14/10/2026.");
    expect(line(/^A conta a receber/)).toBeNull();
  });

  it.each([
    ["the fee gives whole cents", secondPart, "300", "R$ 5,00"],
    ["the retirada did not come from a ticket", { ...secondPart, ticket_id: null, ticket_scale_code: null }, "260", "R$ 4,33"],
  ])("gives the exact value when %s", async (_when, withdrawal, fee, value) => {
    const { line, type } = await openFee(withdrawal);
    await type(fee);
    expect(line(/^Valor: /)).toBe(`Valor: ${value}. A conta a receber vence em 14/10/2026.`);
    expect(line(/^A conta a receber/)).toBe(`A conta a receber muda de R$ 4,16 para ${value}.`);
  });
});

describe("A retirada maior que o saldo do produtor", () => {
  it("charges only the grain that was his and shows the rest as grain to buy", async () => {
    const user = userEvent.setup();
    serveSettings();
    serveWithdrawal(() => beyond);
    renderPage(<WithdrawalPage id={WITHDRAWAL_ID} />);
    expect(plain((await screen.findByText(/^A retirada está registrada/)).textContent)).toBe(
      "A retirada está registrada: R$ 800,00 a receber de Ana, com a taxa de R$ 2,00 por saca sobre 400,00 sc.",
    );
    expect(plain(screen.getByText(/passaram do saldo do produtor/).textContent)).toBe(
      "Na hora da saída, 100,00 sc passaram do saldo do produtor e não pagam a taxa. Se ele ainda dever, a dívida está em Dívidas de grão.",
    );
    expect(screen.getByText("Grão a comprar")).toBeInTheDocument();
    expect(screen.getByText("Cobrada")).toBeInTheDocument();
    expect(screen.queryByText("Isenta")).not.toBeInTheDocument();

    const [define] = screen.getAllByRole("button", { name: "Definir taxa" });
    await user.click(define as HTMLElement);
    const [line] = await screen.findAllByText(/^Valor: /);
    expect(plain(line?.textContent ?? null)).toBe("Valor: 400,00 sc × R$ 2,00 = R$ 800,00.");
    expect(plain(screen.getByText(/são grão a comprar/).textContent)).toBe(
      "100,00 sc são grão a comprar e não entram no valor.",
    );
  });

  it.each([
    ["changes", { ...beyond, charge: { fee_per_sack: 250, value: 125_000 }, title_amount: 125_000 }, "A conta a receber muda de R$ 1.250,00 para R$ 1.000,00."],
    ["is removed", charged, "A conta a receber de R$ 250,00 será removida."],
  ])("says in Definir taxa that the conta %s, even with the fee it already has", async (_what, withdrawal, text) => {
    const user = userEvent.setup();
    serveSettings();
    serveWithdrawal(() => withdrawal);
    renderPage(<WithdrawalPage id={withdrawal.id} />);
    const [define] = await screen.findAllByRole("button", { name: "Definir taxa" });
    await user.click(define as HTMLElement);
    const dialog = await screen.findByRole("dialog");
    const line = within(dialog).getByText(/^A conta a receber/, { ignore: "[role=status]" });
    expect(plain(line.textContent)).toBe(text);
    expect(plain(within(dialog).getByRole("status").textContent)).toContain(text);
  });

  it("follows the fee that is typed, down to zero", async () => {
    const user = userEvent.setup();
    serveSettings();
    serveWithdrawal(() => beyond);
    renderPage(<WithdrawalPage id={WITHDRAWAL_ID} />);
    const [define] = await screen.findAllByRole("button", { name: "Definir taxa" });
    await user.click(define as HTMLElement);
    const dialog = await screen.findByRole("dialog");
    const fee = within(dialog).getByRole("textbox", { name: "Taxa de secagem e limpeza" });
    const line = () => plain(within(dialog).getByText(/^A conta a receber/, { ignore: "[role=status]" }).textContent);
    await user.clear(fee);
    await user.type(fee, "150");
    expect(line()).toBe("A conta a receber muda de R$ 800,00 para R$ 600,00.");
    await user.clear(fee);
    await user.type(fee, "0");
    expect(line()).toBe("A conta a receber de R$ 800,00 será removida.");
    await waitFor(
      () => expect(plain(within(dialog).getByRole("status").textContent)).toMatch(/será removida\.$/),
      { timeout: 5_000 },
    );
  });

  it("waits for a fee only on the grain that was his", async () => {
    serveSettings();
    serveWithdrawal(() => ({ ...beyond, status: "pending", charge: null, title_id: null }));
    renderPage(<WithdrawalPage id={WITHDRAWAL_ID} />);
    expect(plain((await screen.findByText(/^A taxa de secagem e limpeza por saca/)).textContent)).toBe(
      "A taxa de secagem e limpeza por saca, sobre 400,00 sc.",
    );
    expect(screen.getByText(/passaram do saldo do produtor/)).toBeInTheDocument();
  });

  it("offers no fee when none of the grain was his", async () => {
    serveSettings();
    serveWithdrawal(() => neverHis);
    renderPage(<WithdrawalPage id={neverHis.id} />);
    expect(await screen.findByRole("heading", { level: 2, name: "Situação: Grão a comprar" })).toBeInTheDocument();
    expect(document.querySelector("[data-slot=page-header-badges]")).toHaveTextContent("Grão a comprar");
    expect(screen.getByText("Não há: o grão a comprar não paga a taxa.")).toBeInTheDocument();
    expect(screen.queryByText(/^Você pode mudar a taxa/)).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Definir taxa" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Não cobrar" })).not.toBeInTheDocument();
  });

  it("offers both actions while grain to buy still has a conta", async () => {
    const user = userEvent.setup();
    serveSettings();
    serveWithdrawal(() => charged);
    const page = renderPage(<WithdrawalPage id={charged.id} />);
    expect(await screen.findByRole("button", { name: "Definir taxa" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Não cobrar" })).toBeInTheDocument();
    page.unmount();

    serveWithdrawals(() => [charged]);
    renderPage(<WithdrawalsPage />);
    const table = await screen.findByRole("table", { name: "Lista de retiradas" });
    await user.click(within(table).getByRole("button", { name: "Ações da retirada de João da Silva" }));
    const menu = await screen.findByRole("menu");
    expect(within(menu).getByRole("menuitem", { name: "Definir taxa" })).toBeInTheDocument();
    expect(within(menu).getByRole("menuitem", { name: "Não cobrar" })).toBeInTheDocument();
  });

  it("shows a sócio's grain to buy and offers a fee only on what was his", async () => {
    serveSettings();
    const free = { fee_exemption: "shareholder" as const, charge: { fee_per_sack: 0, value: 0 }, title_id: null };
    serveWithdrawal(() => ({ ...beyond, ...free }));
    const first = renderPage(<WithdrawalPage id={WITHDRAWAL_ID} />);
    expect(await screen.findByRole("heading", { level: 2, name: "Situação: Sócio · sem taxa" })).toBeInTheDocument();
    expect(screen.getByText(/passaram do saldo do produtor/)).toBeInTheDocument();
    expect(screen.getAllByRole("button", { name: "Definir taxa" })).toHaveLength(2);
    first.unmount();

    serveWithdrawal(() => ({ ...neverHis, ...free }));
    renderPage(<WithdrawalPage id={neverHis.id} />);
    expect(await screen.findByRole("heading", { level: 2, name: "Situação: Sócio · sem taxa" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Definir taxa" })).not.toBeInTheDocument();
  });

  it("shows the grain to buy in the list, but not of an undone withdrawal", async () => {
    const user = userEvent.setup();
    serveSettings();
    serveWithdrawals(() => [
      beyond,
      neverHis,
      { ...beyond, id: "01960000-0000-7000-8000-0000000003fb", producer_name: "Bia", status: "canceled" },
    ]);
    renderPage(<WithdrawalsPage />);
    const table = await screen.findByRole("table", { name: "Lista de retiradas" });
    expect(
      within(table).getAllByText((_, element) => plain(element?.textContent ?? null) === "100,00 sc a comprar"),
    ).toHaveLength(2);
    expect(within(table).getAllByText("Grão a comprar")).toHaveLength(1);
    await user.click(within(table).getByRole("button", { name: "Ações da retirada de João da Silva" }));
    const menu = await screen.findByRole("menu");
    expect(within(menu).getByRole("menuitem", { name: "Ver retirada" })).toBeInTheDocument();
    expect(within(menu).queryByRole("menuitem", { name: "Definir taxa" })).not.toBeInTheDocument();
    expect(within(menu).queryByRole("menuitem", { name: "Não cobrar" })).not.toBeInTheDocument();
  });

  it("marks on the phone the withdrawal that was all grain to buy", async () => {
    setViewportWidth(360);
    serveSettings();
    serveWithdrawals(() => [beyond, neverHis]);
    renderPage(<WithdrawalsPage />);
    const list = await screen.findByRole("list", { name: "Lista de retiradas" });
    expect(within(list).getAllByText("Grão a comprar")).toHaveLength(1);
  });
});
