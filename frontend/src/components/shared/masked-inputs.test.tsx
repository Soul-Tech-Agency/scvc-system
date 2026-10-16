import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState, type ComponentType } from "react";
import { describe, expect, it } from "vitest";

import { CepInput } from "./cep-input";
import { DocumentInput } from "./document-input";
import { PhoneInput } from "./phone-input";

type TextInput = ComponentType<{
  value: string;
  onChange: (value: string) => void;
  "aria-label": string;
}>;

function Controlled({ input: Input, initial = "" }: { input: TextInput; initial?: string }) {
  const [value, setValue] = useState(initial);
  return (
    <>
      <Input aria-label="Campo" value={value} onChange={setValue} />
      <output>{value}</output>
    </>
  );
}

const field = () => screen.getByRole("textbox", { name: "Campo" });
const output = () => screen.getByRole("status");

describe("DocumentInput", () => {
  it("masks a CPF and keeps the digits", async () => {
    render(<Controlled input={DocumentInput} />);

    await userEvent.type(field(), "52998224725");

    expect(field()).toHaveValue("529.982.247-25");
    expect(output()).toHaveTextContent("52998224725");
  });

  it("switches to the alphanumeric CNPJ mask on a letter and keeps it in uppercase", async () => {
    render(<Controlled input={DocumentInput} />);

    await userEvent.type(field(), "12abc34501de35");

    expect(field()).toHaveValue("12.ABC.345/01DE-35");
    expect(output()).toHaveTextContent("12ABC34501DE35");
    expect(field()).toHaveAttribute("autocapitalize", "characters");
    expect(field()).toHaveAttribute("autocomplete", "off");
  });

  it("accepts a formatted paste", async () => {
    render(<Controlled input={DocumentInput} />);

    await userEvent.click(field());
    await userEvent.paste("11.222.333/0001-81");

    expect(output()).toHaveTextContent("11222333000181");
  });
});

describe("PhoneInput", () => {
  it("masks a mobile and sends it with +55", async () => {
    render(<Controlled input={PhoneInput} />);

    await userEvent.type(field(), "14999999999");

    expect(field()).toHaveValue("(14) 99999-9999");
    expect(output()).toHaveTextContent("+5514999999999");
    expect(field()).toHaveAttribute("autocomplete", "tel-national");
    expect(field()).toHaveAttribute("inputmode", "tel");
  });

  it("removes a pasted country code", async () => {
    render(<Controlled input={PhoneInput} />);

    await userEvent.click(field());
    await userEvent.paste("+55 (14) 3333-4444");

    expect(field()).toHaveValue("(14) 3333-4444");
    expect(output()).toHaveTextContent("+551433334444");
  });

  it("shows a value from the API", () => {
    render(<Controlled input={PhoneInput} initial="+5555999998888" />);

    expect(field()).toHaveValue("(55) 99999-8888");
  });

  it("lets the screen turn the browser's suggestion off", () => {
    render(<PhoneInput aria-label="Novo celular" autoComplete="off" value="" onChange={() => {}} />);

    const input = screen.getByRole("textbox", { name: "Novo celular" });
    expect(input).toHaveAttribute("autocomplete", "off");
    expect(input).toHaveAttribute("type", "tel");
  });
});

describe("CepInput", () => {
  it("masks the CEP and keeps 8 digits", async () => {
    render(<Controlled input={CepInput} />);

    await userEvent.type(field(), "17500000");

    expect(field()).toHaveValue("17500-000");
    expect(output()).toHaveTextContent("17500000");
    expect(field()).toHaveAttribute("autocomplete", "postal-code");
  });
});
