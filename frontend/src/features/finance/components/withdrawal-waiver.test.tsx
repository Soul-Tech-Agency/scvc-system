import { screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { restrictedTo } from "@/test/render";

import { WITHDRAWAL_ID, aWithdrawal, sacks, someSettings } from "../test/factories";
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
  waiver_allocations: [{ id: "a1", service_contract_id: CONTRACT_A, number: "001/2026", position: 1, quantity: sacks(100) }],
});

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
  });

  it("values only the grain that was his, as the next version recorded it", async () => {
    const user = userEvent.setup();
    serveSettings();
    serveWithdrawal(() =>
      aWithdrawal({ quantity: sacks(500), charged_quantity: sacks(400), charge: { fee_per_sack: 200, value: 80_000 } }),
    );
    renderPage(<WithdrawalPage id={WITHDRAWAL_ID} />);
    const [define] = await screen.findAllByRole("button", { name: "Definir taxa" });
    await user.click(define as HTMLElement);
    const [line] = await screen.findAllByText(/^Valor: /);
    expect(plain(line?.textContent ?? null)).toBe("Valor: 400,00 sc × R$ 2,00 = R$ 800,00.");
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
