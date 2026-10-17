import { describe, expect, it } from "vitest";

import { aBankAccount, aPixAccount, aPlainAccount } from "../test/payment-accounts";
import { accountSummaryText } from "./payment-account-labels";

describe("accountSummaryText", () => {
  it("names the way, without the key or the account number", () => {
    const list = [
      aPixAccount({ pix: { key_type: "document", key: "52998224725" } }),
      aBankAccount({ holder: null }),
      aPlainAccount("check"),
    ];
    expect(list.map((account) => accountSummaryText(account, list))).toEqual([
      "PIX (CPF ou CNPJ)",
      "Conta bancária 001, agência 0101",
      "Cheque",
    ]);
    const random = aPixAccount({ pix: { key_type: "random", key: "123e4567-e89b-12d3-a456-426614174000" } });
    expect(accountSummaryText(random, [random])).toBe("PIX (chave aleatória)");
    const email = aPixAccount({ pix: { key_type: "email", key: "joao@fazenda.com.br" } });
    expect(accountSummaryText(email, [email])).toBe("PIX (e-mail)");
  });

  it("adds the holder when someone else receives", () => {
    const account = aBankAccount();
    expect(accountSummaryText(account, [account])).toBe(
      "Conta bancária 001, agência 0101 de Maria Souza",
    );
  });

  it("adds the date, in Brasília time, only to the accounts that would read the same", () => {
    const first = aPixAccount();
    const second = aPixAccount({ id: "a2", primary: false, created_at: "2026-10-15T12:10:00Z" });
    const other = aPlainAccount("cash");
    const list = [first, second, other];
    expect(accountSummaryText(first, list)).toBe("PIX (celular), cadastrada em 10/10/2026 às 09:00");
    expect(accountSummaryText(second, list)).toBe("PIX (celular), cadastrada em 15/10/2026 às 09:10");
    expect(accountSummaryText(other, list)).toBe("Dinheiro");
  });

  it("numbers the accounts registered in the same minute in the list's order", () => {
    const later = aPixAccount({ id: "b", primary: false, created_at: "2026-10-10T12:00:40Z" });
    const earlier = aPixAccount({ id: "c", primary: false, created_at: "2026-10-10T12:00:10Z" });
    const principal = aPixAccount({ id: "z", primary: true, created_at: "2026-10-10T12:00:50Z" });
    const list = [later, earlier, principal];
    const base = "PIX (celular), cadastrada em 10/10/2026 às 09:00";
    expect(accountSummaryText(principal, list)).toBe(`${base} (1 de 3)`);
    expect(accountSummaryText(earlier, list)).toBe(`${base} (2 de 3)`);
    expect(accountSummaryText(later, list)).toBe(`${base} (3 de 3)`);
  });

  it("counts the account itself when the list does not have it yet", () => {
    const account = aPixAccount({ id: "new", primary: false, created_at: "2026-10-12T12:00:00Z" });
    expect(accountSummaryText(account, [aPixAccount()])).toBe(
      "PIX (celular), cadastrada em 12/10/2026 às 09:00",
    );
  });
});
