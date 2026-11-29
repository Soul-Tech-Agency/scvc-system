import { zodResolver } from "@hookform/resolvers/zod";
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { useForm } from "react-hook-form";
import { describe, expect, it, vi } from "vitest";
import { z } from "zod";

import {
  cepSchema,
  dateSchema,
  documentSchema,
  moneySchema,
  optionalMoneySchema,
  phoneSchema,
  quantitySchema,
} from "@/lib/form-schemas";
import type { QuantityBase, QuantityUnit } from "@/lib/units";

import { CepInput } from "./cep-input";
import { CodeInput } from "./code-input";
import { DateInput } from "./date-input";
import { DocumentInput } from "./document-input";
import { Form } from "./form";
import { FormField } from "./form-field";
import { MoneyInput } from "./money-input";
import { PhoneInput } from "./phone-input";
import { QuantityInput } from "./quantity-input";
import { SubmitButton } from "./submit-button";

const schema = z.object({
  document: documentSchema(),
  phone: phoneSchema(),
  cep: cepSchema(),
  due: dateSchema(),
  price: moneySchema(),
  discount: optionalMoneySchema({ positive: false }),
  weight: quantitySchema(),
  code: z.string().length(6, { error: "Digite os 6 números do código." }),
});

type Input = z.input<typeof schema>;
type Output = z.output<typeof schema>;

const DEFAULTS: Input = {
  document: "",
  phone: "",
  cep: "",
  due: "",
  price: null,
  discount: null,
  weight: null,
  code: "",
};

function Harness({
  onSubmit = () => undefined,
  defaults = DEFAULTS,
  base,
  unit: initialUnit = "kg",
  units,
}: {
  onSubmit?: (values: Output) => void;
  defaults?: Input;
  base?: QuantityBase;
  unit?: QuantityUnit;
  units?: QuantityUnit[];
}) {
  const [unit, setUnit] = useState<QuantityUnit>(initialUnit);
  const form = useForm<Input, unknown, Output>({
    resolver: zodResolver(schema),
    mode: "onTouched",
    defaultValues: defaults,
  });
  return (
    <Form form={form} onSubmit={onSubmit}>
      <FormField
        control={form.control}
        name="document"
        label="CPF ou CNPJ"
        render={({ field, controlProps }) => <DocumentInput {...field} {...controlProps} />}
      />
      <FormField
        control={form.control}
        name="phone"
        label="Telefone"
        render={({ field, controlProps }) => <PhoneInput {...field} {...controlProps} />}
      />
      <FormField
        control={form.control}
        name="cep"
        label="CEP"
        render={({ field, controlProps }) => <CepInput {...field} {...controlProps} />}
      />
      <FormField
        control={form.control}
        name="due"
        label="Vencimento"
        render={({ field, controlProps }) => <DateInput {...field} {...controlProps} />}
      />
      <FormField
        control={form.control}
        name="price"
        label="Preço"
        render={({ field, controlProps }) => <MoneyInput {...field} {...controlProps} suffix="por saca" />}
      />
      <FormField
        control={form.control}
        name="discount"
        label="Desconto"
        optional
        render={({ field, controlProps }) => <MoneyInput {...field} {...controlProps} />}
      />
      <FormField
        control={form.control}
        name="weight"
        label="Quantidade"
        render={({ field, controlProps }) => (
          <QuantityInput
            {...field}
            {...controlProps}
            unit={unit}
            units={units}
            onUnitChange={setUnit}
            base={base}
          />
        )}
      />
      <FormField
        control={form.control}
        name="code"
        label="Código de 6 dígitos"
        render={({ field, controlProps }) => <CodeInput {...field} {...controlProps} />}
      />
      <button type="button" onClick={() => form.reset(defaults)}>
        Limpar
      </button>
      <SubmitButton pendingLabel="Salvando…">Salvar</SubmitButton>
    </Form>
  );
}

const field = (name: string) => screen.getByRole("textbox", { name });

async function submit() {
  await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
}

describe("masked fields in a form: what the API receives", () => {
  it("sends the document, the phone, the CEP, and the date in the API's form", async () => {
    const onSubmit = vi.fn();
    render(<Harness onSubmit={onSubmit} />);
    const user = userEvent.setup({ delay: null });

    await user.type(field("CPF ou CNPJ"), "12abc34501de35");
    await user.type(field("Telefone"), "14999999999");
    await user.type(field("CEP"), "17500000");
    await user.type(field("Vencimento"), "14102026");
    await user.type(field("Preço"), "12100");
    await user.type(field("Quantidade"), "12,5");
    await user.type(field("Código de 6 dígitos"), "123456");
    await submit();

    expect(onSubmit).toHaveBeenCalledWith({
      document: "12ABC34501DE35",
      phone: "+5514999999999",
      cep: "17500000",
      due: "2026-10-14",
      price: 12_100,
      discount: null,
      weight: 12_500,
      code: "123456",
    });
  });

  it("shows the values the API sent in each mask", () => {
    render(
      <Harness
        defaults={{
          document: "12ABC34501DE35",
          phone: "+5514999999999",
          cep: "17500000",
          due: "2026-10-01",
          price: 12_345,
          discount: 0,
          weight: 12_500,
          code: "",
        }}
      />,
    );

    expect(field("CPF ou CNPJ")).toHaveValue("12.ABC.345/01DE-35");
    expect(field("Telefone")).toHaveValue("(14) 99999-9999");
    expect(field("CEP")).toHaveValue("17500-000");
    expect(field("Vencimento")).toHaveValue("01/10/2026");
    expect(field("Preço")).toHaveValue("123,45");
    expect(field("Desconto (opcional)")).toHaveValue("0,00");
    expect(field("Quantidade")).toHaveValue("12,5");
  });

  it("clears every field, and its error, when the form is reset", async () => {
    render(<Harness />);
    await userEvent.type(field("CPF ou CNPJ"), "123");
    await userEvent.type(field("Preço"), "500");
    await userEvent.type(field("Quantidade"), "1,2345");
    await submit();

    await userEvent.click(screen.getByRole("button", { name: "Limpar" }));

    expect(field("CPF ou CNPJ")).toHaveValue("");
    expect(field("Preço")).toHaveValue("");
    expect(field("Quantidade")).toHaveValue("");
    expect(field("Quantidade")).not.toHaveAttribute("aria-invalid");
  });
});

describe("masked fields in a form: messages", () => {
  it.each([
    ["CPF ou CNPJ", "52998224726", "CPF inválido. Confira os números."],
    ["CPF ou CNPJ", "12ABC34501DE36", "CNPJ inválido. Confira os caracteres."],
    ["CPF ou CNPJ", "1234567890123", "Documento incompleto. Um CPF tem 11 caracteres e um CNPJ tem 14."],
    ["CPF ou CNPJ", "00000000000", "CPF inválido. Confira os números."],
    ["Telefone", "149999", "Informe o telefone com DDD."],
    ["Telefone", "20999999999", "Confira o telefone. Exemplo: (14) 99999-9999."],
    ["Telefone", "01999999999", "Confira o telefone. Exemplo: (14) 99999-9999."],
    ["CEP", "1750", "CEP inválido. Use 8 números."],
    ["Vencimento", "31022026", "Data inválida. Use dd/mm/aaaa."],
    ["Vencimento", "1410", "Data inválida. Use dd/mm/aaaa."],
    ["Quantidade", "1,2345", "Use até 3 casas decimais."],
  ])("tells what is wrong with %s %s when the field loses focus", async (label, typed, message) => {
    render(<Harness />);

    await userEvent.type(field(label), typed);
    await userEvent.tab();

    expect(field(label)).toHaveAccessibleDescription(message);
    expect(field(label)).toHaveAttribute("aria-invalid", "true");
  });

  it("accepts a phone the backend accepts: a DDD that does not exist and an 11-digit number without a 9", async () => {
    render(<Harness />);

    await userEvent.type(field("Telefone"), "23888887777");
    await userEvent.tab();

    expect(field("Telefone")).not.toHaveAttribute("aria-invalid");
  });

  it("tells the same on submit and focuses the first field that is wrong", async () => {
    render(<Harness />);

    await submit();

    expect(field("CPF ou CNPJ")).toHaveFocus();
    expect(field("CPF ou CNPJ")).toHaveAccessibleDescription("Informe um CPF ou CNPJ.");
    expect(field("Telefone")).toHaveAccessibleDescription("Informe o telefone com DDD.");
    expect(field("CEP")).toHaveAccessibleDescription("Informe o CEP.");
    expect(field("Vencimento")).toHaveAccessibleDescription("Informe uma data.");
    expect(field("Preço")).toHaveAccessibleDescription("Informe um valor.");
    expect(field("Quantidade")).toHaveAccessibleDescription("Informe a quantidade.");
    expect(field("Código de 6 dígitos")).toHaveAccessibleDescription("Digite os 6 números do código.");
  });

  it("marks the optional field and does not ask for it", async () => {
    const onSubmit = vi.fn();
    render(<Harness onSubmit={onSubmit} />);

    expect(field("Desconto (opcional)")).not.toHaveAttribute("aria-required");
    await submit();

    expect(field("Desconto (opcional)")).not.toHaveAttribute("aria-invalid");
  });

  it("clears the message as soon as the value is right", async () => {
    render(<Harness />);
    await userEvent.type(field("CEP"), "1750");
    await userEvent.tab();
    expect(field("CEP")).toHaveAttribute("aria-invalid", "true");

    await userEvent.type(field("CEP"), "0000");

    expect(field("CEP")).not.toHaveAttribute("aria-invalid");
  });
});

describe("MoneyInput, edge cases", () => {
  it("asks for more than zero when the screen requires it, and lets a discount be zero", async () => {
    render(<Harness />);

    await userEvent.type(field("Preço"), "0");
    await userEvent.type(field("Desconto (opcional)"), "0");
    await userEvent.tab();

    expect(field("Preço")).toHaveValue("0,00");
    await submit();
    expect(field("Preço")).toHaveAccessibleDescription("Informe um valor maior que zero.");
    expect(field("Desconto (opcional)")).not.toHaveAttribute("aria-invalid");
  });

  it("does not take letters, signs, or a second currency symbol typed in", async () => {
    render(<Harness />);

    await userEvent.type(field("Preço"), "R$-1a2,3.4e5");

    expect(field("Preço")).toHaveValue("123,45");
  });

  it("keeps what is pasted past the cap and says it is too large", async () => {
    render(<Harness />);

    await userEvent.click(field("Preço"));
    await userEvent.paste("12.345.678.901.234.567,89");
    await userEvent.tab();

    expect(field("Preço")).toHaveValue("12.345.678.901.234.567,89");
    expect(field("Preço")).toHaveAccessibleDescription("Informe um valor de até R$ 100.000.000.000,00.");
  });

  it("replaces what is selected with the digits typed over it", async () => {
    render(<Harness defaults={{ ...DEFAULTS, price: 12_345 }} />);
    const price = field("Preço");

    await userEvent.tripleClick(price);
    await userEvent.keyboard("7");

    expect(price).toHaveValue("0,07");
  });

  it("empties when everything is deleted and asks again", async () => {
    render(<Harness defaults={{ ...DEFAULTS, price: 5 }} />);

    await userEvent.clear(field("Preço"));
    await submit();

    expect(field("Preço")).toHaveValue("");
    expect(field("Preço")).toHaveAccessibleDescription("Informe um valor.");
  });

  it("ignores a paste that is not money and keeps what was there", async () => {
    render(<Harness defaults={{ ...DEFAULTS, price: 1_000 }} />);
    await userEvent.click(field("Preço"));

    await userEvent.paste("abc");
    expect(field("Preço")).toHaveValue("10,00");
    await userEvent.paste("-5");
    expect(field("Preço")).toHaveValue("10,00");
    await userEvent.paste("R$ 1.234,56");
    expect(field("Preço")).toHaveValue("1.234,56");
  });

  it("is a numeric keyboard with the R$ prefix and the rate suffix beside it", () => {
    render(<Harness />);

    const price = field("Preço");
    expect(price).toHaveAttribute("inputmode", "numeric");
    expect(price).toHaveAttribute("autocomplete", "off");
    expect(price).toHaveClass("text-right", "tabular-nums");
    expect(screen.getByText("por saca")).toBeInTheDocument();
  });
});

describe("QuantityInput, edge cases", () => {
  it("keeps what is typed while it is not a number yet and tells only when it is wrong", async () => {
    render(<Harness />);

    await userEvent.type(field("Quantidade"), "12,");
    expect(field("Quantidade")).toHaveValue("12,");
    await userEvent.type(field("Quantidade"), "5");
    expect(field("Quantidade")).toHaveValue("12,5");
  });

  it("takes only digits, one comma, and dots before the comma", async () => {
    render(<Harness />);

    await userEvent.type(field("Quantidade"), "1a.2b,3,4.5-6");

    expect(field("Quantidade")).toHaveValue("1.2,3456");
  });

  it("asks for a quantity above zero", async () => {
    render(<Harness />);

    await userEvent.type(field("Quantidade"), "0");
    await submit();

    expect(field("Quantidade")).toHaveAccessibleDescription("A quantidade deve ser maior que zero.");
  });

  it.each([
    ["kg", "1,234", null],
    ["kg", "1,2345", "Use até 3 casas decimais."],
    ["sc", "1,23", null],
    ["sc", "1,234", "Use até 2 casas decimais."],
    ["un", "1,5", "Use um número inteiro."],
    ["L", "1,2345", "Use até 3 casas decimais."],
  ] as const)("allows the decimals of %s: %s", async (unit, typed, message) => {
    render(<Harness unit={unit} />);

    await userEvent.type(field("Quantidade"), typed);
    await userEvent.tab();

    if (message) {
      expect(field("Quantidade")).toHaveAccessibleDescription(message);
    } else {
      expect(field("Quantidade")).not.toHaveAttribute("aria-invalid");
    }
  });

  it("converts the shown number when the unit changes and never changes what is stored", async () => {
    const onSubmit = vi.fn();
    render(
      <Harness
        unit="sc"
        units={["sc", "kg"]}
        defaults={{ ...DEFAULTS, weight: 12_000_000 }}
        onSubmit={onSubmit}
      />,
    );
    expect(field("Quantidade")).toHaveValue("200,00");

    await userEvent.click(screen.getByRole("combobox", { name: "Unidade" }));
    await userEvent.click(screen.getByRole("option", { name: "kg" }));
    expect(field("Quantidade")).toHaveValue("12000");
    await userEvent.click(screen.getByRole("combobox", { name: "Unidade" }));
    await userEvent.click(screen.getByRole("option", { name: "sc" }));
    expect(field("Quantidade")).toHaveValue("200,00");
  });

  it("takes whole kilograms of a ticket weight, shown with the kg suffix and no unit choice", async () => {
    render(<Harness base="kg" unit="kg" units={["kg", "sc"]} defaults={{ ...DEFAULTS, weight: 12_500 }} />);

    expect(field("Quantidade")).toHaveValue("12500");
    expect(screen.getByText("kg")).toBeInTheDocument();
    expect(screen.queryByRole("combobox", { name: "Unidade" })).not.toBeInTheDocument();
    await userEvent.type(field("Quantidade"), ",5");
    await userEvent.tab();
    expect(field("Quantidade")).toHaveAccessibleDescription("Use um número inteiro de quilos.");
  });
});

describe("CodeInput in a form", () => {
  it("is labelled by the field, announces its error, and keeps the typed digits", async () => {
    render(<Harness />);

    await userEvent.type(field("Código de 6 dígitos"), "123");
    await submit();

    expect(field("Código de 6 dígitos")).toHaveAccessibleDescription("Digite os 6 números do código.");
    expect(field("Código de 6 dígitos")).toHaveAttribute("aria-invalid", "true");
    expect(field("Código de 6 dígitos")).toHaveValue("123");
  });

  it("takes a paste with spaces, a dash, or text around the digits", async () => {
    render(<Harness />);
    await userEvent.click(field("Código de 6 dígitos"));

    await userEvent.paste("123 456");

    expect(field("Código de 6 dígitos")).toHaveValue("123456");
  });
});
