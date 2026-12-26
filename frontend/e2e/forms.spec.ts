import { expect, test, type Page } from "@playwright/test";

import { focusIndicatorProblems, wcagViolations as wcagViolationsOfPage, wcagViolationsWhileSelectIsOpen } from "./support/axe";
import { openInteractivePage, startInteractiveServer } from "./support/interactive-page";

test.beforeAll(async () => {
  await startInteractiveServer("forms");
});

async function open(page: Page, scenario?: string) {
  await openInteractivePage(page, "forms", scenario ? { search: `?erro=${scenario}` } : {});
}

async function fillValid(page: Page) {
  await page.getByLabel("Nome", { exact: true }).fill("Maria da Silva");
  await page.getByLabel("CPF ou CNPJ").fill("52998224725");
  await page.getByLabel("Telefone").fill("14999999999");
  await page.getByLabel("CEP").fill("17500000");
  await page.getByLabel("Data de nascimento").fill("14101990");
  await page.getByLabel("Preço").fill("12100");
  await page.getByLabel("Quantidade").fill("200,5");
  await page.getByLabel("Código de 6 dígitos").fill("123456");
  await page.getByRole("checkbox", { name: "Ver Membros", exact: true }).check();
}

async function submitted(page: Page) {
  return page.evaluate(() => window.submitted);
}

function wcagViolations(page: Page) {
  return wcagViolationsOfPage(page);
}

function isPhone(page: Page): boolean {
  return (page.viewportSize()?.width ?? 1280) < 768;
}

test.describe("form controls: values sent to the API", () => {
  test("sends cents, grams, digits, +55 and yyyy-MM-dd", async ({ page }) => {
    await open(page);
    await fillValid(page);

    await page.getByRole("button", { name: "Salvar" }).click();

    await expect(page.getByRole("status").filter({ hasText: "Enviado" })).toBeVisible();
    expect(await submitted(page)).toEqual([
      {
        name: "Maria da Silva",
        document: "52998224725",
        phone: "+5514999999999",
        cep: "17500000",
        birth: "1990-10-14",
        amount: 12100,
        weight: 12030000,
        code: "123456",
        note: "",
        permissions: ["member:read"],
      },
    ]);
  });

  test("sends an alphanumeric CNPJ in uppercase without punctuation", async ({ page }) => {
    await open(page);
    await fillValid(page);

    await page.getByLabel("CPF ou CNPJ").fill("");
    await page.getByLabel("CPF ou CNPJ").pressSequentially("12.abc.345/01de-35");
    await expect(page.getByLabel("CPF ou CNPJ")).toHaveValue("12.ABC.345/01DE-35");
    await page.getByRole("button", { name: "Salvar" }).click();

    await expect(page.getByRole("status").filter({ hasText: "Enviado" })).toBeVisible();
    expect((await submitted(page))?.[0]?.document).toBe("12ABC34501DE35");
  });
});

test.describe("form controls: messages", () => {
  test("shows every message of the spec on submit, focuses the first invalid field, and summarizes", async ({ page }) => {
    await open(page);

    await page.getByRole("button", { name: "Salvar" }).click();

    await expect(page.getByLabel("Nome", { exact: true })).toBeFocused();
    await expect(page.getByLabel("Nome", { exact: true })).toHaveAccessibleDescription("Informe o nome.");
    await expect(page.getByLabel("CPF ou CNPJ")).toHaveAccessibleDescription("Informe um CPF ou CNPJ.");
    await expect(page.getByLabel("Telefone")).toHaveAccessibleDescription("Informe o telefone com DDD.");
    await expect(page.getByLabel("CEP")).toHaveAccessibleDescription("Informe o CEP.");
    await expect(page.getByLabel("Data de nascimento")).toHaveAccessibleDescription("Informe uma data.");
    await expect(page.getByLabel("Preço")).toHaveAccessibleDescription("Informe um valor.");
    await expect(page.getByLabel("Quantidade")).toHaveAccessibleDescription("Informe a quantidade.");
    await expect(page.getByLabel("Código de 6 dígitos")).toHaveAccessibleDescription(
      "Digite os 6 números do código.",
    );
    await expect(page.getByRole("alert").filter({ hasText: "Corrija os campos marcados para continuar." })).toBeVisible();
    await expect(page.getByRole("group", { name: "Permissões" })).toHaveAccessibleDescription(
      "Escolha ao menos uma permissão.",
    );
  });

  test("shows the document, phone, CEP, date, price, and quantity messages when the field loses focus", async ({ page }) => {
    await open(page);
    const cases: [string, string, string][] = [
      ["CPF ou CNPJ", "52998224726", "CPF inválido. Confira os números."],
      ["CPF ou CNPJ", "12ABC34501DE36", "CNPJ inválido. Confira os caracteres."],
      ["CPF ou CNPJ", "1234567890123", "Documento incompleto. Um CPF tem 11 caracteres e um CNPJ tem 14."],
      ["Telefone", "149999", "Informe o telefone com DDD."],
      ["Telefone", "20999999999", "Confira o telefone. Exemplo: (14) 99999-9999."],
      ["CEP", "1750", "CEP inválido. Use 8 números."],
      ["Data de nascimento", "31022026", "Data inválida. Use dd/mm/aaaa."],
      ["Data de nascimento", "1410", "Data inválida. Use dd/mm/aaaa."],
      ["Quantidade", "1,234", "Use até 2 casas decimais."],
    ];

    for (const [label, typed, message] of cases) {
      const field = page.getByLabel(label);
      await field.fill("");
      await field.pressSequentially(typed);
      await field.blur();
      await expect(field, `${label} with ${typed}`).toHaveAccessibleDescription(message);
      await expect(field).toHaveAttribute("aria-invalid", "true");
    }
  });

  test("asks for a price above zero and a quantity above zero", async ({ page }) => {
    await open(page);

    await page.getByLabel("Preço").pressSequentially("0");
    await page.getByLabel("Preço").blur();
    await page.getByLabel("Quantidade").pressSequentially("0");
    await page.getByLabel("Quantidade").blur();

    await expect(page.getByLabel("Preço")).toHaveAccessibleDescription("Informe um valor maior que zero.");
    await expect(page.getByLabel("Quantidade")).toHaveAccessibleDescription("A quantidade deve ser maior que zero.");
  });

  test("announces a field error as an alert", async ({ page }) => {
    await open(page);

    await page.getByLabel("CEP").pressSequentially("17");
    await page.getByLabel("CEP").blur();

    await expect(page.getByRole("alert").filter({ hasText: "CEP inválido. Use 8 números." })).toBeVisible();
  });
});

test.describe("form controls: API errors", () => {
  for (const [scenario, message] of [
    ["500", "Erro interno. Tente novamente."],
    ["502", "O serviço de notas não respondeu."],
    ["409", "Este registro já existe ou foi alterado por outra pessoa."],
    ["403", "Você não tem permissão para esta ação."],
    ["404", "Registro não encontrado."],
    ["network", "Sem conexão com o servidor. Confira a internet e tente de novo."],
  ] as const) {
    test(`shows the ${scenario} message in a toast that stays, and keeps what was typed`, async ({ page }) => {
      await open(page, scenario);
      await fillValid(page);

      await page.getByRole("button", { name: "Salvar" }).click();

      const toast = page.getByRole("status").filter({ hasText: message }).or(
        page.locator("[data-sonner-toast]").filter({ hasText: message }),
      );
      await expect(toast.first()).toBeVisible();
      await expect(page.getByLabel("Nome", { exact: true })).toHaveValue("Maria da Silva");
      await expect(page.getByLabel("CPF ou CNPJ")).toHaveValue("529.982.247-25");
      await expect(page.getByLabel("Preço")).toHaveValue("121,00");
      await expect(page.getByLabel("Quantidade")).toHaveValue("200,5");
      await expect(page.getByLabel("Código de 6 dígitos")).toHaveValue("123456");
      await expect(page.getByRole("button", { name: "Salvar" })).toBeEnabled();
      await expect(page.getByLabel("Nome", { exact: true })).toBeEnabled();
      expect(await submitted(page)).toBeUndefined();
      await page.waitForTimeout(6_000);
      await expect(page.locator("[data-sonner-toast]").filter({ hasText: message })).toBeVisible();
      await expect(page.getByRole("button", { name: "Fechar" })).toBeVisible();
    });
  }

  test("puts a 422 invalid on its field and moves the focus there", async ({ page }) => {
    await open(page, "422");
    await fillValid(page);

    await page.getByRole("button", { name: "Salvar" }).click();

    await expect(page.getByLabel("CPF ou CNPJ")).toBeFocused();
    await expect(page.getByLabel("CPF ou CNPJ")).toHaveAccessibleDescription(
      "Este CPF ou CNPJ já está cadastrado.",
    );
  });

  test("puts a 422 invalid for a field the form lacks in the form's alert", async ({ page }) => {
    await open(page, "422-unknown");
    await fillValid(page);

    await page.getByRole("button", { name: "Salvar" }).click();

    await expect(page.getByRole("alert").filter({ hasText: "Confira a companhia." })).toBeVisible();
  });

  test("keeps the keyboard where it was after a failed submit", async ({ page }) => {
    await open(page, "500");
    await fillValid(page);
    await page.getByLabel("Código de 6 dígitos").focus();

    await page.keyboard.press("Enter");

    await expect(page.locator("[data-sonner-toast]")).toBeVisible();
    await expect(page.getByLabel("Nome", { exact: true })).toBeEnabled();
    const focused = await page.evaluate(() => {
      const active = document.activeElement;
      return active === document.body ? "body" : (active?.getAttribute("aria-label") ?? active?.tagName);
    });
    expect(focused, "focus fell to the page after the form was disabled and enabled again").not.toBe("body");
  });
});

test.describe("form: submitting", () => {
  test("submits once when Enter is pressed twice quickly", async ({ page }) => {
    await open(page);
    await fillValid(page);
    await page.getByLabel("Nome", { exact: true }).focus();

    await page.keyboard.press("Enter");
    await page.keyboard.press("Enter");

    await expect(page.getByRole("status").filter({ hasText: "Enviado" })).toBeVisible();
    expect(await submitted(page)).toHaveLength(1);
  });

  test("asks before discarding what was typed and goes back to the field", async ({ page }) => {
    await open(page);
    await page.getByLabel("Nome", { exact: true }).fill("Maria");

    await page.getByRole("button", { name: "Cancelar" }).click();

    const dialog = page.getByRole("alertdialog", { name: "Descartar as alterações?" });
    await expect(dialog).toBeVisible();
    await expect(dialog).toContainText("O que você digitou será perdido.");
    await expect(dialog.getByRole("button", { name: "Continuar editando" })).toBeFocused();
    await page.keyboard.press("Tab");
    await expect(dialog.getByRole("button", { name: "Descartar" })).toBeFocused();
    await page.keyboard.press("Tab");
    await expect(dialog.getByRole("button", { name: "Continuar editando" })).toBeFocused();
    await page.keyboard.press("Escape");
    await expect(dialog).toBeHidden();
    await expect(page.getByRole("button", { name: "Cancelar" })).toBeFocused();
    await expect(page.getByLabel("Nome", { exact: true })).toHaveValue("Maria");
  });

  test("warns the browser before leaving a dirty form", async ({ page }) => {
    await open(page);
    await page.getByLabel("Nome", { exact: true }).fill("Maria");

    const prevented = await page.evaluate(() => {
      const event = new Event("beforeunload", { cancelable: true });
      window.dispatchEvent(event);
      return event.defaultPrevented;
    });

    expect(prevented).toBe(true);
  });
});

test.describe("form: after a save that stays on the page", () => {
  test("saves again after the person edits what was just saved", async ({ page }) => {
    await open(page);
    await fillValid(page);
    await page.getByRole("button", { name: "Salvar" }).click();
    await expect(page.getByRole("status").filter({ hasText: "Enviado" })).toBeVisible();

    await page.getByLabel("Nome", { exact: true }).fill("Maria de Souza");
    await page.getByRole("button", { name: "Salvar" }).click();

    await expect.poll(async () => (await submitted(page))?.length).toBe(2);
  });
});

test.describe("form: keyboard only", () => {
  test("goes through the fields in reading order, fills them, and submits with Enter", async ({ page }) => {
    await open(page);
    await page.getByLabel("Nome", { exact: true }).focus();

    const steps: [string, string][] = [
      ["Nome", "Maria da Silva"],
      ["CPF ou CNPJ", "52998224725"],
      ["Telefone", "14999999999"],
      ["CEP", "17500000"],
      ["Data de nascimento", "14101990"],
    ];
    for (const [label, text] of steps) {
      await expect(page.getByLabel(label, { exact: true })).toBeFocused();
      await page.keyboard.type(text);
      await page.keyboard.press("Tab");
    }
    await expect(page.getByRole("button", { name: "Abrir calendário" })).toBeFocused();
    await page.keyboard.press("Tab");
    await expect(page.getByLabel("Preço")).toBeFocused();
    await page.keyboard.type("12100");
    await page.keyboard.press("Tab");
    await expect(page.getByLabel("Quantidade")).toBeFocused();
    await page.keyboard.type("200,5");
    await page.keyboard.press("Tab");
    await expect(page.getByRole("combobox", { name: "Unidade" })).toBeFocused();
    await page.keyboard.press("Tab");
    await expect(page.getByLabel("Código de 6 dígitos")).toBeFocused();
    await page.keyboard.type("123456");
    await page.keyboard.press("Tab");
    await expect(page.getByLabel("Observação")).toBeFocused();
    await page.keyboard.type("Entrega na safra");

    await page.getByRole("checkbox", { name: "Ver Membros", exact: true }).focus();
    await page.keyboard.press("Space");
    await expect(page.getByRole("checkbox", { name: "Ver Membros", exact: true })).toBeChecked();
    await page.getByLabel("Nome", { exact: true }).focus();
    await page.keyboard.press("Enter");

    await expect(page.getByRole("status").filter({ hasText: "Enviado" })).toBeVisible();
    expect((await submitted(page))?.[0]).toMatchObject({
      amount: 12100,
      weight: 12030000,
      note: "Entrega na safra",
    });
  });

  test("keeps Enter inside the observation for a new line", async ({ page }) => {
    await open(page);
    await fillValid(page);

    await page.getByLabel("Observação").focus();
    await page.keyboard.type("linha 1");
    await page.keyboard.press("Enter");
    await page.keyboard.type("linha 2");

    await expect(page.getByLabel("Observação")).toHaveValue("linha 1\nlinha 2");
    expect(await submitted(page)).toBeUndefined();
  });

  test("changes the unit with the keyboard and keeps the stored value", async ({ page }) => {
    await open(page);
    await page.getByLabel("Quantidade").fill("200");

    await page.getByRole("combobox", { name: "Unidade" }).focus();
    await page.keyboard.press("Enter");
    await page.getByRole("option", { name: "kg" }).click();

    await expect(page.getByLabel("Quantidade")).toHaveValue("12000");
  });

  test("opens the calendar with the keyboard, picks a day with the arrows, and returns the focus", async ({ page }) => {
    await open(page);
    await page.getByLabel("Data de nascimento").fill("14101990");

    await page.getByRole("button", { name: "Abrir calendário" }).focus();
    await page.keyboard.press("Enter");
    await expect(page.getByRole("grid")).toBeVisible();
    await expect(page.getByRole("gridcell", { selected: true })).toContainText("14");
    await page.keyboard.press("ArrowRight");
    await page.keyboard.press("Enter");

    await expect(page.getByRole("textbox", { name: "Data de nascimento" })).toHaveValue("15/10/1990");
    await expect(page.getByRole("button", { name: "Abrir calendário" })).toBeFocused();
  });

  test("closes the calendar with the first Esc, and shows the tooltip of its button only on hover", async ({ page }) => {
    test.skip(isPhone(page), "the tooltip is for desktop");
    await open(page);
    const button = page.getByRole("button", { name: "Abrir calendário" });

    await button.focus();
    await expect(page.getByRole("tooltip")).toHaveCount(0);
    await page.keyboard.press("Enter");
    await expect(page.getByRole("grid")).toBeVisible();
    await page.keyboard.press("Escape");

    await expect(page.getByRole("grid")).toHaveCount(0);
    await expect(button).toBeFocused();
    await page.getByLabel("Nome", { exact: true }).hover();
    await button.hover();
    await expect(page.getByRole("tooltip")).toHaveText("Abrir calendário");
  });

  test("shows the calendar in Portuguese, starting on Sunday, marking today in Brasília time", async ({ page }) => {
    await page.clock.install({ time: new Date("2026-10-15T01:30:00Z") });
    await open(page);

    await page.getByRole("button", { name: "Abrir calendário" }).click();

    await expect(page.getByRole("grid")).toBeVisible();
    const headers = await page.locator("[role='grid'] thead th").allTextContents();
    expect(headers.map((header) => header.toLowerCase().normalize("NFD").replace(/[\u0300-\u036f]/g, "").slice(0, 3))).toEqual([
      "dom",
      "seg",
      "ter",
      "qua",
      "qui",
      "sex",
      "sab",
    ]);
    await expect(page.getByText(/outubro/i).first()).toBeVisible();
    await expect(page.locator("[data-today='true']")).toContainText("14");
  });
});

test.describe("form: masks while editing", () => {
  test("keeps the caret where the person is editing in the middle of a document", async ({ page }) => {
    await open(page);
    const field = page.getByLabel("CPF ou CNPJ");
    await field.pressSequentially("52998224725");
    await expect(field).toHaveValue("529.982.247-25");

    await field.evaluate((element: HTMLInputElement) => element.setSelectionRange(5, 5));
    await page.keyboard.press("Backspace");
    await page.keyboard.type("9");

    const caret = await field.evaluate((element: HTMLInputElement) => element.selectionStart);
    expect(caret, "the caret jumped to the end while editing in the middle").toBeLessThan(14);
  });

  test("keeps the caret where the person is editing in the middle of a date", async ({ page }) => {
    await open(page);
    const field = page.getByLabel("Data de nascimento");
    await field.pressSequentially("14101990");
    await field.evaluate((element: HTMLInputElement) => element.setSelectionRange(2, 2));

    await page.keyboard.press("Backspace");
    await page.keyboard.type("2");

    await expect(field).toHaveValue("12/10/1990");
    const caret = await field.evaluate((element: HTMLInputElement) => element.selectionStart);
    expect(caret, "the caret jumped to the end while editing in the middle").toBeLessThan(10);
  });

  test("keeps a money value past the cap at the cap and says the maximum", async ({ page }) => {
    await open(page);
    const field = page.getByLabel("Preço");

    await field.pressSequentially("99999999999999999999");
    await field.blur();

    await expect(field).toHaveValue("100.000.000.000,00");
    await expect(field).toHaveAccessibleDescription("Informe um valor de até R$ 100.000.000.000,00.");
  });
});

test.describe("form: phone", () => {
  test("a DDD 55 mobile typed digit by digit keeps its area code", async ({ page }) => {
    await open(page);
    const field = page.getByLabel("Telefone");

    await field.pressSequentially("55999998888");

    await expect(field).toHaveValue("(55) 99999-8888");
  });

  for (const pasted of ["+55 (14) 99999-9999", "5514999999999", "(14) 99999-9999", "14 99999 9999"]) {
    test(`reads a pasted ${pasted}`, async ({ page }) => {
      await open(page);
      const field = page.getByLabel("Telefone");

      await field.fill(pasted);

      await expect(field).toHaveValue("(14) 99999-9999");
    });
  }
});

test.describe("form: money paste", () => {
  for (const [pasted, shown] of [
    ["1.234,56", "1.234,56"],
    ["1234,56", "1.234,56"],
    ["1234.56", "1.234,56"],
    ["R$ 1.234", "1.234,00"],
    ["0,5", "0,50"],
  ]) {
    test(`reads a pasted ${pasted} as pt-BR money`, async ({ page }) => {
      await open(page);
      const field = page.getByLabel("Preço");
      await field.focus();

      await field.evaluate((element: HTMLInputElement, text: string) => {
        const data = new DataTransfer();
        data.setData("text/plain", text);
        element.dispatchEvent(
          new ClipboardEvent("paste", { clipboardData: data, bubbles: true, cancelable: true }),
        );
      }, pasted);

      await expect(field).toHaveValue(shown);
    });
  }
});

test.describe("form: accessibility", () => {
  test("the empty form has no WCAG 2.2 AA violations", { tag: "@visual" }, async ({ page }) => {
    await open(page);

    expect(await wcagViolations(page)).toEqual([]);
  });

  test("the form with every error showing has no WCAG 2.2 AA violations", { tag: "@visual" }, async ({ page }) => {
    await open(page);
    await page.getByRole("button", { name: "Salvar" }).click();
    await expect(page.getByRole("alert").filter({ hasText: "Corrija os campos" })).toBeVisible();

    expect(await wcagViolations(page)).toEqual([]);
  });

  test("the filled form has no WCAG 2.2 AA violations", { tag: "@visual" }, async ({ page }) => {
    await open(page);
    await fillValid(page);

    expect(await wcagViolations(page)).toEqual([]);
  });

  test("the open calendar has no WCAG 2.2 AA violations", { tag: "@visual" }, async ({ page }) => {
    test.slow();
    await open(page);
    await page.getByLabel("Data de nascimento").fill("14101990");
    await page.getByRole("button", { name: "Abrir calendário" }).click();
    await expect(page.getByRole("grid")).toBeVisible();

    expect(await wcagViolations(page)).toEqual([]);
  });

  test("the open unit list has no WCAG 2.2 AA violations", { tag: "@visual" }, async ({ page }) => {
    await open(page);
    await page.getByRole("combobox", { name: "Unidade" }).click();
    await expect(page.getByRole("option", { name: "kg" })).toBeVisible();

    expect(await wcagViolationsWhileSelectIsOpen(page)).toEqual([]);
  });

  test("the discard dialog has no WCAG 2.2 AA violations", { tag: "@visual" }, async ({ page }) => {
    await open(page);
    await page.getByLabel("Nome", { exact: true }).fill("Maria");
    await page.getByRole("button", { name: "Cancelar" }).click();
    await expect(page.getByRole("alertdialog")).toBeVisible();

    expect(await wcagViolations(page)).toEqual([]);
  });

  test("an error toast has no WCAG 2.2 AA violations", { tag: "@visual" }, async ({ page }) => {
    await open(page, "500");
    await fillValid(page);
    await page.getByRole("button", { name: "Salvar" }).click();
    await expect(page.locator("[data-sonner-toast]")).toBeVisible();
    await expect(page.locator("[data-sonner-toast]")).toHaveCSS("opacity", "1");
    await expect(page.locator("[data-sonner-toast]")).toHaveAttribute("data-mounted", "true");

    expect(await wcagViolations(page)).toEqual([]);
  });

  test("the form with errors has no violations in dark mode at 360 px", { tag: "@visual" }, async ({ page }) => {
    await page.setViewportSize({ width: 360, height: 800 });
    await page.emulateMedia({ colorScheme: "dark" });
    await open(page);
    await page.getByRole("button", { name: "Salvar" }).click();
    await expect(page.getByRole("alert").filter({ hasText: "Corrija os campos" })).toBeVisible();

    expect(await wcagViolations(page)).toEqual([]);
  });

  test("the unit list of the quantity field reaches 4.5:1 in dark mode", { tag: "@visual" }, async ({ page }) => {
    await page.emulateMedia({ colorScheme: "dark" });
    await open(page);

    expect(await wcagViolationsOfPage(page)).toEqual([]);
  });
});

test.describe("form: phone-sized screens", () => {
  test.beforeEach(async ({ page }) => {
    await page.setViewportSize({ width: 360, height: 800 });
  });

  test("does not scroll sideways", async ({ page }) => {
    await open(page);
    await page.getByRole("button", { name: "Salvar" }).click();

    const overflow = await page.evaluate(
      () => document.documentElement.scrollWidth - document.documentElement.clientWidth,
    );
    expect(overflow).toBeLessThanOrEqual(0);
  });

  test("keeps the Save and Cancel bar at the bottom, side by side, 48 px high", async ({ page }) => {
    await open(page);

    const bar = page.locator("[data-slot='form-actions']");
    const box = await bar.boundingBox();
    expect(box?.y ?? 0).toBeGreaterThan(700);
    const cancel = await page.getByRole("button", { name: "Cancelar" }).boundingBox();
    const save = await page.getByRole("button", { name: "Salvar" }).boundingBox();
    expect(cancel?.height).toBeCloseTo(48, 2);
    expect(save?.height).toBeCloseTo(48, 2);
    expect(Math.abs((cancel?.y ?? 0) - (save?.y ?? 1))).toBeLessThanOrEqual(1);
    expect(Math.abs((cancel?.width ?? 0) - (save?.width ?? 1))).toBeLessThanOrEqual(1);
  });

  test("makes every control at least 44 px high", async ({ page }) => {
    await open(page);

    const small = await page.evaluate(() => {
      const controls = document.querySelectorAll<HTMLElement>(
        "main input, main textarea, main button, main [role='combobox'], main [role='checkbox']",
      );
      const result: string[] = [];
      for (const control of controls) {
        const rect = control.getBoundingClientRect();
        if (rect.width === 0 || rect.height === 0) continue;
        if (control.closest("[data-slot='input-otp']") && control.tagName === "INPUT") continue;
        const target = control.closest("label") ?? control;
        const box = target.getBoundingClientRect();
        if (box.height < 43.5) {
          const name = control.getAttribute("aria-label") ?? control.textContent?.trim() ?? control.id;
          result.push(`${control.tagName.toLowerCase()} "${name}" is ${Math.round(box.height)} px high`);
        }
      }
      return result;
    });
    expect(small).toEqual([]);
  });

  test("does not hide the focused control under the sticky bar", async ({ page }) => {
    await open(page);
    await page.getByLabel("Nome", { exact: true }).focus();

    const hidden: string[] = [];
    for (let step = 0; step < 40; step += 1) {
      const result = await page.evaluate(() => {
        const active = document.activeElement;
        const bar = document.querySelector("[data-slot='form-actions']");
        if (!active || active === document.body || !bar || bar.contains(active)) return null;
        const a = active.getBoundingClientRect();
        const b = bar.getBoundingClientRect();
        const overlaps = a.bottom > b.top && a.top < b.bottom && a.right > b.left && a.left < b.right;
        const name =
          active.getAttribute("aria-label") ||
          active.textContent?.trim() ||
          active.closest("[data-slot='field']")?.querySelector("label")?.textContent ||
          active.tagName;
        return overlaps ? `${active.tagName.toLowerCase()} "${name}"` : "";
      });
      if (result) hidden.push(result);
      await page.keyboard.press("Tab");
    }
    expect(hidden).toEqual([]);
  });

  test("shows the permissions as a block per resource with labelled 44 px choices", async ({ page }) => {
    await open(page);

    await expect(page.getByRole("table")).toHaveCount(0);
    const members = page.getByRole("group", { name: "Membros" });
    await expect(members.getByRole("checkbox")).toHaveCount(4);
    const label = await members.locator("label").first().boundingBox();
    expect(label?.height).toBeGreaterThanOrEqual(43.99);
  });

  test("the sheet of the date has the calendar fully inside the screen", async ({ page }) => {
    await open(page);
    await page.getByRole("button", { name: "Abrir calendário" }).click();

    const box = await page.getByRole("grid").boundingBox();
    expect((box?.x ?? -1) >= 0).toBe(true);
    expect((box?.x ?? 0) + (box?.width ?? 0)).toBeLessThanOrEqual(360);
  });
});

test.describe("form: desktop layout", () => {
  test.skip(({ page }) => isPhone(page), "desktop only");

  test("right-aligns Cancelar then the primary button at the end of the form", async ({ page }) => {
    await open(page);

    const cancel = await page.getByRole("button", { name: "Cancelar" }).boundingBox();
    const save = await page.getByRole("button", { name: "Salvar" }).boundingBox();
    expect(cancel?.x ?? 0).toBeLessThan(save?.x ?? 0);
    const main = await page.getByRole("main").boundingBox();
    expect((save?.x ?? 0) + (save?.width ?? 0)).toBeGreaterThan((main?.x ?? 0) + (main?.width ?? 0) - 40);
  });

  test("shows the permissions as a table with a dash and the hidden text where an action does not exist", async ({ page }) => {
    await open(page);

    const company = page.getByRole("row", { name: /Dados da companhia/ });
    await expect(company.getByText("não existe")).toHaveCount(3);
    await expect(company.getByRole("checkbox", { name: "Editar Dados da companhia" })).toBeVisible();
  });
});

test.describe("form: toast and reflow", () => {
  test("lifts the error toast above the sticky bar on a phone", async ({ page }) => {
    await page.setViewportSize({ width: 360, height: 800 });
    await open(page, "500");
    await fillValid(page);

    await page.getByRole("button", { name: "Salvar" }).click();

    const toast = page.locator("[data-sonner-toast]");
    await expect(toast).toBeVisible();
    await expect(toast).toHaveAttribute("data-mounted", "true");
    await expect(toast).toHaveCSS("opacity", "1");
    await expect.poll(async () => {
      const box = await toast.boundingBox();
      return Math.round((box?.y ?? 0) + (box?.height ?? 0));
    }).toBeLessThanOrEqual(720);
    const toastBox = await toast.boundingBox();
    const buttons = await page.getByRole("button", { name: "Cancelar" }).boundingBox();
    expect((toastBox?.y ?? 0) + (toastBox?.height ?? 0)).toBeLessThanOrEqual(buttons?.y ?? 0);
    expect(toastBox?.width).toBeGreaterThan(300);
  });

  test("does not scroll sideways at 320 px wide", async ({ page }) => {
    await page.setViewportSize({ width: 320, height: 700 });
    await open(page);
    await page.getByRole("button", { name: "Salvar" }).click();

    const overflow = await page.evaluate(
      () => document.documentElement.scrollWidth - document.documentElement.clientWidth,
    );
    expect(overflow).toBeLessThanOrEqual(0);
  });

  test("announces the permission error with the group and describes the group by it", async ({ page }) => {
    await open(page);
    await fillValid(page);
    await page.getByRole("checkbox", { name: "Ver Membros", exact: true }).uncheck();

    await page.getByRole("button", { name: "Salvar" }).click();

    await expect(page.getByRole("group", { name: "Permissões" })).toHaveAccessibleDescription(
      "Escolha ao menos uma permissão.",
    );
  });

  test("moves the focus to the permissions when they are the only thing wrong", async ({ page }) => {
    await open(page);
    await fillValid(page);
    await page.getByRole("checkbox", { name: "Ver Membros", exact: true }).uncheck();

    await page.getByRole("button", { name: "Salvar" }).click();
    await expect(page.getByRole("alert").filter({ hasText: "Escolha ao menos uma permissão." })).toBeVisible();

    const inside = await page.evaluate(() => Boolean(document.activeElement?.closest("fieldset fieldset")));
    expect(inside).toBe(true);
  });
});

test.describe("form: focus", () => {
  test("shows a focus indicator on every tab stop of the form", { tag: "@visual" }, async ({ page }) => {
    await open(page);
    await page.getByLabel("Nome", { exact: true }).focus();

    expect(await focusIndicatorProblems(page, 40)).toEqual([]);
  });
});

test.describe("form: the access code field", () => {
  test("has six slots of 44 px, a numeric keyboard, and the device code suggestion", async ({ page }) => {
    await open(page);

    const slots = page.locator("[data-slot='input-otp-slot']");
    await expect(slots).toHaveCount(6);
    for (const slot of await slots.all()) {
      const box = await slot.boundingBox();
      expect(box?.width).toBeCloseTo(44, 2);
      expect(box?.height).toBeCloseTo(44, 2);
    }
    const input = page.getByLabel("Código de 6 dígitos");
    await expect(input).toHaveAttribute("autocomplete", "one-time-code");
    await expect(input).toHaveAttribute("inputmode", "numeric");
  });

  test("takes a paste with a space or a dash, and ignores letters", async ({ page }) => {
    await open(page);
    const input = page.getByLabel("Código de 6 dígitos");
    await input.focus();

    await input.evaluate((element: HTMLInputElement) => {
      const data = new DataTransfer();
      data.setData("text/plain", "123-456");
      element.dispatchEvent(new ClipboardEvent("paste", { clipboardData: data, bubbles: true, cancelable: true }));
    });
    await expect(input).toHaveValue("123456");

    await input.fill("");
    await page.keyboard.type("1a2b3");
    await expect(input).toHaveValue("123");
  });

  test("marks the filled slots and keeps the digits on screen after a wrong submit", async ({ page }) => {
    await open(page);
    await page.getByLabel("Código de 6 dígitos").fill("12");

    await page.getByRole("button", { name: "Salvar" }).click();

    await expect(page.getByLabel("Código de 6 dígitos")).toHaveAccessibleDescription("Digite os 6 números do código.");
    await expect(page.locator("[data-slot='input-otp-slot']").first()).toHaveText("1");
    await expect(page.locator("[data-slot='input-otp-slot']").nth(1)).toHaveText("2");
  });
});

test.describe("form: Brasília time on a computer set to another zone", () => {
  test.use({ timezoneId: "Pacific/Kiritimati" });

  test("marks today in the calendar as the day in Brasília", async ({ page }) => {
    const brasilia = new Intl.DateTimeFormat("en-CA", { timeZone: "America/Sao_Paulo" }).format(new Date());
    await open(page);

    await page.getByRole("button", { name: "Abrir calendário" }).click();

    await expect(page.locator("[data-today='true']")).toHaveAttribute("data-day", brasilia);
  });

  test("keeps the chosen day as typed, whatever the zone of the computer", async ({ page }) => {
    await open(page);
    await fillValid(page);
    await page.getByRole("button", { name: "Abrir calendário" }).click();
    await page.getByRole("grid").getByRole("button", { name: /20 de/ }).first().click();
    await page.getByRole("button", { name: "Salvar" }).click();

    await expect(page.getByRole("status").filter({ hasText: "Enviado" })).toBeVisible();
    expect((await submitted(page))?.[0]?.birth).toMatch(/^\d{4}-\d{2}-20$/);
  });
});

