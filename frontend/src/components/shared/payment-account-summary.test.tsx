import { act, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import type { components } from "@/lib/api/schema";

import { PaymentAccountSummary, type PaymentAccountSummaryAccount } from "./payment-account-summary";

type PaymentAccountData = components["schemas"]["PaymentAccountData"];
type TitlePaymentAccountData = components["schemas"]["TitlePaymentAccountData"];

function anAccount(overrides: Partial<PaymentAccountData> = {}): PaymentAccountData {
  return {
    id: "01960000-0000-7000-8000-0000000000e1",
    partner_id: "01960000-0000-7000-8000-0000000000b1",
    method: "pix",
    pix: { key_type: "phone", key: "+5514999991111" },
    bank_account: null,
    holder: null,
    notes: null,
    primary: true,
    created_at: "2026-10-14T12:00:00Z",
    deleted_at: null,
    ...overrides,
  };
}

function valueOf(label: string): string {
  const term = screen.getByText(label, { selector: "dt" });
  return term.nextElementSibling?.textContent ?? "";
}

describe("PaymentAccountSummary", () => {
  it("shows a PIX key with its type, the principal badge, the holder, and the empty notes", () => {
    render(<PaymentAccountSummary account={anAccount()} partnerName="Pedro" />);

    expect(screen.getByText("Principal")).toBeInTheDocument();
    expect(screen.getByText("PIX")).toBeInTheDocument();
    expect(valueOf("Tipo da chave")).toBe("Celular");
    expect(valueOf("Chave")).toBe("(14) 99999-1111");
    expect(valueOf("Titular")).toBe("O próprio Pedro");
    expect(valueOf("Observações")).toContain("não informado");
  });

  it.each([
    ["document", "52998224725", "529.982.247-25"],
    ["email", "Pedro@Fazenda.com.br", "pedro@fazenda.com.br"],
    ["random", "123e4567-e89b-12d3-a456-426614174000", "123e4567-e89b-12d3-a456-426614174000"],
  ])("writes a %s key as its type asks", (keyType, key, shown) => {
    render(
      <PaymentAccountSummary
        account={anAccount({ pix: { key_type: keyType as "document" | "email" | "random", key } })}
        partnerName="Pedro"
      />,
    );

    expect(valueOf("Chave")).toBe(shown);
  });

  it("shows a bank account with the bank and kind, and someone else as the holder", () => {
    render(
      <PaymentAccountSummary
        account={anAccount({
          method: "bank_account",
          pix: null,
          bank_account: { bank_code: "001", branch: "0101", number: "12345-6", kind: "checking" },
          holder: { name: "Maria Souza", document: "12345678909" },
          notes: "Conta da esposa",
          primary: false,
        })}
        partnerName="Pedro"
      />,
    );

    expect(screen.queryByText("Principal")).not.toBeInTheDocument();
    expect(screen.getByText("Conta bancária (TED)")).toBeInTheDocument();
    expect(valueOf("Banco")).toBe("001 · Corrente");
    expect(valueOf("Agência")).toBe("0101");
    expect(valueOf("Conta")).toBe("12345-6");
    expect(valueOf("Titular")).toBe("Maria Souza · 123.456.789-09");
    expect(valueOf("Observações")).toBe("Conta da esposa");
    expect(screen.getByRole("button", { name: "Copiar agência" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Copiar número da conta" })).toBeInTheDocument();
  });

  it.each([
    ["boleto", "Boleto"],
    ["check", "Cheque"],
    ["cash", "Dinheiro"],
  ] as const)("shows only the holder and the notes for %s", (method, label) => {
    render(
      <PaymentAccountSummary
        account={anAccount({ method, pix: null, primary: false })}
        partnerName="Pedro"
      />,
    );

    expect(screen.getByText(label)).toBeInTheDocument();
    expect(screen.queryByText("Chave")).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /Copiar/ })).not.toBeInTheDocument();
    expect(valueOf("Titular")).toBe("O próprio Pedro");
  });

  it("takes the principal account of a conta a pagar, as the title sends it", () => {
    const account: TitlePaymentAccountData = {
      method: "pix",
      pix: { key_type: "document", key: "52998224725" },
      bank_account: null,
      holder: null,
      notes: "o boleto chega por e-mail",
    };
    const summary: PaymentAccountSummaryAccount = { ...account, primary: true };
    render(<PaymentAccountSummary account={summary} partnerName="João da Silva" action={<a href="/x">Ver</a>} />);

    expect(screen.getByText("Principal")).toBeInTheDocument();
    expect(valueOf("Titular")).toBe("O próprio João da Silva");
    expect(screen.getByRole("link", { name: "Ver" })).toBeInTheDocument();
  });

  it("copies the key, says so without the value, and goes back to Copiar after three seconds", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    try {
      const user = userEvent.setup({ advanceTimers: vi.advanceTimersByTime });
      const writeText = vi.spyOn(navigator.clipboard, "writeText");
      render(<PaymentAccountSummary account={anAccount()} partnerName="Pedro" />);

      await user.click(screen.getByRole("button", { name: "Copiar chave PIX" }));

      expect(writeText).toHaveBeenCalledWith("+5514999991111");
      const copied = await screen.findByRole("button", { name: "Copiado chave PIX" });
      expect(copied.querySelector("svg.lucide-check")).toBeInTheDocument();
      const status = screen.getAllByRole("status").find((element) => element.textContent !== "");
      expect(status).toHaveTextContent("Chave PIX copiada.");
      expect(status).not.toHaveTextContent("99999");
      act(() => {
        vi.advanceTimersByTime(3_000);
      });
      expect(screen.getByRole("button", { name: "Copiar chave PIX" })).toBeInTheDocument();
    } finally {
      vi.useRealTimers();
    }
  });
});
