import { expect, test } from "@playwright/test";

import { EXPENSE_ID, aCategory } from "@/features/finance/test/factories";
import {
  ACCOUNT_ID,
  MONTH,
  SAMPLE_LINE_ID,
  aMatch,
  aMonthDetail,
  aReconciliation,
  aSampleLine,
  aSystemRow,
} from "@/features/finance/period-close/test/factories";

import { DATASETS, expectAccessible, expectReachable, open, pageOf } from "./finance-commerce-world";
import { wcagViolations } from "./support/axe";
import { chooseFirstOption } from "./support/combobox";

const NEXT_LINE_ID = "0c000000-0000-4000-8000-000000000003";

for (const dataset of DATASETS) {
  test(`a fee of the statement becomes an entry already matched, with ${dataset.name}`, { tag: "@visual" }, async ({
    page,
  }) => {
    const account = { id: ACCOUNT_ID, name: "Banco Exemplo", kind: "bank" };
    const memo = `TARIFA ${dataset.product}`;
    const fee = aSampleLine({ memo_display: `${memo} 123.456.789-09`, suggestions: ["t1"] });
    const next = aSampleLine({ id: NEXT_LINE_ID, posted_on: "2026-07-28" });
    const sent: unknown[] = [];
    let data = aReconciliation({
      account,
      missing_in_system: [fee, next],
      missing_in_statement: [aSystemRow({ transaction_id: "t1" })],
    });
    await open(page, `/financeiro/fechamento/${MONTH}/${ACCOUNT_ID}`, dataset, {
      "GET /period-closes/months/*": () => ({ status: 200, body: { data: aMonthDetail() } }),
      "GET /accounts/*/reconciliations/*": () => ({ status: 200, body: { data } }),
      "GET /categories": () => ({ status: 200, body: pageOf([aCategory({ name: "Tarifas bancárias" })], 100) }),
      "POST /accounts/*/reconciliations/*/lines/*/transaction": (request, params) => {
        sent.push({ line: params[2], body: request.postDataJSON() });
        data = aReconciliation({
          account,
          missing_in_system: [next],
          matched: [aMatch({ kind: "manual", created_by_name: "Ana", created_at: "2026-08-04T12:00:00Z", lines: [fee] })],
        });
        return { status: 201, body: { data } };
      },
    });
    const post = (day: number) => page.getByRole("button", { name: `Lançar ${day}/07/2026, −R$ 47,00` });
    await expect(post(28)).toBeVisible();
    await expectAccessible(page);

    await post(27).click();
    const dialog = page.getByRole("dialog", { name: "Lançar do extrato" });
    await expect(dialog.getByText("Banco Exemplo · 27/07/2026 · Saída de R$ 47,00")).toBeVisible();
    await expect(dialog.getByText(/^O sistema já tem 1 lançamento de R\$\s47,00 perto desta data\./)).toBeVisible();
    await expect(dialog.getByRole("textbox", { name: "Descrição" })).toHaveValue(memo);
    const category = dialog.getByRole("combobox", { name: "Categoria" });
    await expect(category).toBeFocused();
    await expectReachable(page, dialog);
    expect(await wcagViolations(page)).toEqual([]);

    await chooseFirstOption(page, category);
    await dialog.getByRole("button", { name: "Lançar saída" }).click();
    await expect(dialog).toBeHidden();
    await expect(page.getByText("Lançado e conciliado. Diferença R$ 0,00.").first()).toBeVisible();
    await expect(post(27)).toHaveCount(0);
    await expect(post(28)).toBeFocused();
    expect(sent).toEqual([{ line: SAMPLE_LINE_ID, body: { category_id: EXPENSE_ID, description: memo } }]);
  });
}
