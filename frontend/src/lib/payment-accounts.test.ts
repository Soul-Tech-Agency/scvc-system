import { describe, expect, it } from "vitest";

import {
  PAYMENT_METHODS,
  bankAccountKindLabel,
  paymentMethodLabel,
  pixKeyTypeLabel,
} from "./payment-accounts";

describe("payment account labels", () => {
  it("names the ways to pay in the order of the form", () => {
    expect(PAYMENT_METHODS.map(paymentMethodLabel)).toEqual([
      "PIX",
      "Conta bancária (TED)",
      "Boleto",
      "Cheque",
      "Dinheiro",
    ]);
  });

  it("names the key types and the account kinds", () => {
    expect(["document", "phone", "email", "random"].map(pixKeyTypeLabel)).toEqual([
      "CPF ou CNPJ",
      "Celular",
      "E-mail",
      "Aleatória",
    ]);
    expect(bankAccountKindLabel("checking")).toBe("Corrente");
    expect(bankAccountKindLabel("savings")).toBe("Poupança");
  });

  it("shows a value it does not know as it came", () => {
    expect(paymentMethodLabel("crypto")).toBe("crypto");
    expect(pixKeyTypeLabel("toString")).toBe("toString");
  });
});
