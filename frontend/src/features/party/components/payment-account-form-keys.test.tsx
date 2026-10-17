import { screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { resetNavigation } from "@/test/navigation";

import {
  button,
  chooseKeyType,
  continueToHolder,
  fillBank,
  fillPix,
  openNewForm,
  paste,
  radio,
  serveRegister,
  stepHeading,
  submitRegister,
  textbox,
} from "../test/payment-account-flows";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

beforeEach(() => {
  resetNavigation();
});

describe("PaymentAccountNewPage, the PIX key by its type", { timeout: 40_000 }, () => {
  it.each([
    ["CPF ou CNPJ", "529.982.247-25", { key_type: "document", key: "52998224725" }],
    ["CPF ou CNPJ", "12.abc.345/01de-35", { key_type: "document", key: "12ABC34501DE35" }],
    ["Celular", "14999991111", { key_type: "phone", key: "+5514999991111" }],
    ["E-mail", "Joao.Silva@Fazenda.com.BR", { key_type: "email", key: "joao.silva@fazenda.com.br" }],
    [
      "Aleatória",
      "123E4567-E89B-12D3-A456-426614174000",
      { key_type: "random", key: "123e4567-e89b-12d3-a456-426614174000" },
    ],
  ])("sends a %s key typed as %s the way the API keeps it", async (keyType, typed, pix) => {
    await openNewForm([]);
    const bodies = serveRegister();

    await fillPix(keyType, typed);
    await continueToHolder();
    await submitRegister();

    await vi.waitFor(() => expect(bodies).toEqual([{ method: "pix", pix }]));
  });

  it.each([
    ["CPF ou CNPJ", "52998224700", "CPF inválido. Confira os números."],
    ["CPF ou CNPJ", "123", "Documento incompleto. Um CPF tem 11 caracteres e um CNPJ tem 14."],
    ["CPF ou CNPJ", "11222333000100", "CNPJ inválido. Confira os caracteres."],
    ["Celular", "", "Informe o telefone com DDD."],
    ["E-mail", "", "Informe o e-mail."],
    ["Aleatória", "", "Informe a chave aleatória."],
  ])("refuses a %s key typed as '%s' with its message and stays on the first step", async (keyType, typed, message) => {
    await openNewForm([]);
    const bodies = serveRegister();

    await userEvent.click(radio("PIX"));
    await chooseKeyType(keyType);
    if (typed) await paste("Chave PIX", typed);
    await userEvent.click(button("Continuar"));

    expect(await screen.findByText(message)).toBeInTheDocument();
    expect(textbox("Chave PIX")).toHaveAttribute("aria-invalid", "true");
    expect(screen.getByRole("heading", { level: 2, name: "Forma de pagamento" })).toBeInTheDocument();
    expect(bodies).toEqual([]);
  });

  it("describes the key by its type and asks the browser to remember nothing", async () => {
    await openNewForm([]);
    await userEvent.click(radio("PIX"));

    await chooseKeyType("CPF ou CNPJ");
    expect(textbox("Chave PIX")).toHaveAccessibleDescription("Digite o CPF ou CNPJ da chave.");
    expect(textbox("Chave PIX")).toHaveAttribute("autocomplete", "off");

    await chooseKeyType("Celular");
    expect(textbox("Chave PIX")).toHaveAccessibleDescription("Digite o celular da chave.");
    expect(textbox("Chave PIX")).toHaveAttribute("inputmode", "tel");
    expect(textbox("Chave PIX")).toHaveAttribute("autocomplete", "off");

    await chooseKeyType("E-mail");
    expect(textbox("Chave PIX")).toHaveAccessibleDescription("Digite o e-mail da chave.");
    expect(textbox("Chave PIX")).toHaveAttribute("type", "email");
    expect(textbox("Chave PIX")).toHaveAttribute("inputmode", "email");
    expect(textbox("Chave PIX")).toHaveAttribute("autocomplete", "off");
    expect(textbox("Chave PIX")).toHaveAttribute("autocapitalize", "none");

    await chooseKeyType("Aleatória");
    expect(textbox("Chave PIX")).toHaveAccessibleDescription("Digite a chave aleatória.");
    expect(textbox("Chave PIX")).toHaveAttribute("autocomplete", "off");
    expect(textbox("Chave PIX")).toHaveAttribute("autocapitalize", "none");
    expect(textbox("Chave PIX")).toHaveAttribute("spellcheck", "false");
  });

  it("clears the key when the type changes, and says so only when there was a key", async () => {
    await openNewForm([]);
    await userEvent.click(radio("PIX"));

    await chooseKeyType("Celular");
    expect(screen.queryByText("Chave PIX limpa: o tipo mudou.")).not.toBeInTheDocument();
    await paste("Chave PIX", "14999991111");
    expect(textbox("Chave PIX")).toHaveValue("(14) 99999-1111");

    await chooseKeyType("E-mail");

    expect(textbox("Chave PIX")).toHaveValue("");
    expect(screen.getByText("Chave PIX limpa: o tipo mudou.")).toBeInTheDocument();
  });
});

describe("PaymentAccountNewPage, the errors of a step", { timeout: 40_000 }, () => {
  it("says how many fields to fix, sends focus to the first one, and marks each field", async () => {
    await openNewForm();

    await userEvent.click(radio("Conta bancária (TED)"));
    await userEvent.click(button("Continuar"));

    expect(await screen.findByText("Corrija 4 campos para continuar.")).toBeInTheDocument();
    expect(screen.getByText("Corrija 4 campos para continuar.")).toHaveAttribute("aria-live", "polite");
    expect(textbox("Banco (código)")).toHaveFocus();
    expect(textbox("Banco (código)")).toHaveAttribute("aria-invalid", "true");
    expect(textbox("Banco (código)")).toHaveAccessibleDescription("Informe o código do banco.");
    expect(textbox("Agência")).toHaveAccessibleDescription("Informe a agência.");
    expect(textbox("Número da conta")).toHaveAccessibleDescription(
      "Informe o número da conta, com o dígito.",
    );
  });

  it("clears the message of a field once it is fixed and the person leaves it", async () => {
    await openNewForm();

    await userEvent.click(radio("Conta bancária (TED)"));
    await userEvent.click(button("Continuar"));
    await screen.findByText("Informe a agência.");
    await paste("Agência", "0101");
    await userEvent.tab();

    await vi.waitFor(() => expect(screen.queryByText("Informe a agência.")).not.toBeInTheDocument());
    expect(textbox("Agência")).not.toHaveAttribute("aria-invalid", "true");
  });
});

describe("PaymentAccountNewPage, what each step asks", { timeout: 40_000 }, () => {
  it("asks the bank's fields as text, a numeric keyboard only for the code, nothing remembered, and the code as an example", async () => {
    await openNewForm();

    await userEvent.click(radio("Conta bancária (TED)"));

    expect(textbox("Banco (código)")).toHaveAttribute("placeholder", "001");
    expect(textbox("Banco (código)")).toHaveAttribute("inputmode", "numeric");
    expect(textbox("Agência")).toHaveAttribute("inputmode", "text");
    expect(textbox("Número da conta")).toHaveAttribute("inputmode", "text");
    for (const name of ["Banco (código)", "Agência", "Número da conta"]) {
      expect(textbox(name)).toHaveAttribute("autocomplete", "off");
      expect(textbox(name)).toHaveAttribute("type", "text");
    }
    expect(screen.getByRole("group", { name: "Tipo de conta" })).toBeInTheDocument();
    expect(radio("Corrente")).toBeInTheDocument();
    expect(radio("Poupança")).toBeInTheDocument();
  });

  it("asks who receives with the partner's name, and the holder only when it is another person", async () => {
    await openNewForm();

    await userEvent.click(radio("Dinheiro"));
    await continueToHolder();

    expect(screen.getByRole("group", { name: "Quem recebe" })).toBeInTheDocument();
    expect(radio("O próprio João da Silva")).toBeChecked();
    expect(screen.queryByRole("textbox", { name: "Nome do titular" })).not.toBeInTheDocument();
    expect(textbox("Observações (opcional)")).toHaveAttribute("placeholder", "Ex.: o boleto chega por e-mail");

    await userEvent.click(radio("Outra pessoa"));

    expect(textbox("Nome do titular")).toHaveAttribute("autocomplete", "off");
    expect(textbox("CPF ou CNPJ do titular")).toBeInTheDocument();
    await userEvent.click(radio("O próprio João da Silva"));
    expect(screen.queryByRole("textbox", { name: "CPF ou CNPJ do titular" })).not.toBeInTheDocument();
  });

  it("sends no holder when the person goes back to the partner himself after typing another", async () => {
    await openNewForm();
    const bodies = serveRegister();

    await userEvent.click(radio("Cheque"));
    await continueToHolder();
    await userEvent.click(radio("Outra pessoa"));
    await paste("Nome do titular", "Maria Souza");
    await paste("CPF ou CNPJ do titular", "11144477735");
    await userEvent.click(radio("O próprio João da Silva"));
    await submitRegister();

    await vi.waitFor(() => expect(bodies).toEqual([{ method: "check" }]));
  });
});

describe("PaymentAccountNewPage, changing the way to pay", { timeout: 40_000 }, () => {
  it("sends only the data of the way that is chosen when the person changes their mind", async () => {
    await openNewForm();
    const bodies = serveRegister();

    await fillPix("E-mail", "joao@fazenda.com.br");
    await fillBank();
    await continueToHolder();
    await submitRegister();

    await vi.waitFor(() =>
      expect(bodies).toEqual([
        {
          method: "bank_account",
          bank_account: { bank_code: "001", branch: "0101", number: "12345-6", kind: "checking" },
        },
      ]),
    );
  });

  it("sends nothing of the bank when the person ends on a boleto", async () => {
    await openNewForm();
    const bodies = serveRegister();

    await fillBank();
    await userEvent.click(radio("Boleto"));
    await continueToHolder();
    await submitRegister();

    await vi.waitFor(() => expect(bodies).toEqual([{ method: "boleto" }]));
  });

  it("keeps what was typed for the bank when the person looks at another way and comes back", async () => {
    await openNewForm();

    await fillBank();
    await userEvent.click(radio("Dinheiro"));
    expect(screen.queryByRole("textbox", { name: "Agência" })).not.toBeInTheDocument();
    await userEvent.click(radio("Conta bancária (TED)"));

    expect(textbox("Banco (código)")).toHaveValue("001");
    expect(textbox("Agência")).toHaveValue("0101");
    expect(textbox("Número da conta")).toHaveValue("12345-6");
    expect(radio("Corrente")).toBeChecked();
  });

  it("announces the fields that appear and the ones that go away, in the polite status", async () => {
    await openNewForm();

    await userEvent.click(radio("Conta bancária (TED)"));
    expect(screen.getByText("Campos da conta bancária mostrados")).toBeInTheDocument();
    await userEvent.click(radio("Cheque"));
    expect(screen.getByText("Campos da conta bancária ocultos")).toBeInTheDocument();
    await userEvent.click(radio("PIX"));
    expect(screen.getByText("Campos do PIX mostrados")).toBeInTheDocument();
    const status = screen.getByText("Campos do PIX mostrados");
    expect(status).toHaveAttribute("role", "status");
    expect(status).toHaveAttribute("aria-live", "polite");
  });

  it("reaches the way to pay and moves between the options with the keyboard alone", async () => {
    await openNewForm();
    const bodies = serveRegister();
    const user = userEvent.setup();

    for (let stops = 0; stops < 12 && document.activeElement !== radio("PIX"); stops += 1) {
      await user.tab();
    }
    expect(radio("PIX")).toHaveFocus();
    for (const next of ["Conta bancária (TED)", "Boleto"]) {
      await user.keyboard("{ArrowDown>}");
      await vi.waitFor(() => expect(radio(next)).toHaveFocus());
      await user.keyboard("{/ArrowDown}");
    }
    expect(radio("Boleto")).toBeChecked();

    for (let stops = 0; stops < 20 && document.activeElement !== button("Continuar"); stops += 1) {
      await user.tab();
    }
    expect(button("Continuar")).toHaveFocus();
    await user.keyboard("{Enter}");
    await stepHeading("Titular e observações (opcional)");
    for (
      let stops = 0;
      stops < 20 && document.activeElement !== button("Cadastrar conta para pagamento");
      stops += 1
    ) {
      await user.tab();
    }
    expect(button("Cadastrar conta para pagamento")).toHaveFocus();
    await user.keyboard("{Enter}");

    await vi.waitFor(() => expect(bodies).toEqual([{ method: "boleto" }]));
  });
});
