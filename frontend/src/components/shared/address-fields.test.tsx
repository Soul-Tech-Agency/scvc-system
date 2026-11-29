import { zodResolver } from "@hookform/resolvers/zod";
import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useForm } from "react-hook-form";
import { describe, expect, it, vi } from "vitest";
import { z } from "zod";

import { ApiError } from "@/lib/api/api-error";
import {
  EMPTY_ADDRESS,
  addressFormValues,
  addressSchema,
  optionalAddressSchema,
  type AddressFormValues,
} from "@/lib/form-schemas";

import { AddressFields } from "./address-fields";
import { Form } from "./form";
import { SubmitButton } from "./submit-button";

const optionalSchema = z.object({ address: optionalAddressSchema() });
const requiredSchema = z.object({ address: addressSchema() });

type Input = { address: AddressFormValues };

function Harness({
  required = false,
  defaults = EMPTY_ADDRESS,
  onSubmit,
}: {
  required?: boolean;
  defaults?: AddressFormValues;
  onSubmit: (values: unknown) => unknown;
}) {
  const form = useForm<Input, unknown, Record<string, unknown>>({
    resolver: zodResolver(required ? requiredSchema : optionalSchema),
    defaultValues: { address: defaults },
  });
  return (
    <Form form={form} onSubmit={onSubmit}>
      <AddressFields control={form.control} name="address" />
      <SubmitButton pendingLabel="Salvando…">Salvar</SubmitButton>
    </Form>
  );
}

const field = (name: string | RegExp) => screen.getByRole("textbox", { name });

async function fillAddress() {
  await userEvent.type(field("CEP"), "17500000");
  await userEvent.type(field("Rua"), " Rua das Flores ");
  await userEvent.type(field("Número"), "S/N");
  await userEvent.type(field("Bairro"), "Centro");
  await userEvent.click(screen.getByRole("combobox", { name: "UF" }));
  await userEvent.click(screen.getByRole("option", { name: "SP · São Paulo" }));
  await userEvent.type(field("Município"), "Marília");
  await userEvent.type(field("Código IBGE do município"), "35-29005x");
}

describe("AddressFields", { timeout: 30_000 }, () => {
  it("labels every field and marks only the complemento as optional", () => {
    render(<Harness onSubmit={vi.fn()} />);

    for (const label of ["CEP", "Rua", "Número", "Bairro", "Município", "Código IBGE do município"]) {
      expect(field(label)).toBeInTheDocument();
    }
    expect(field("Complemento (opcional)")).toBeInTheDocument();
    expect(screen.getByRole("combobox", { name: "UF" })).toBeInTheDocument();
    expect(field("Rua")).toHaveAttribute("autocomplete", "address-line1");
    expect(field("Código IBGE do município")).toHaveAttribute("inputmode", "numeric");
  });

  it("sends no address when the optional block is empty", async () => {
    const onSubmit = vi.fn();
    render(<Harness onSubmit={onSubmit} />);

    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    await waitFor(() => expect(onSubmit).toHaveBeenCalledWith({ address: null }));
  });

  it("asks for every field but the complemento once any of them is filled", async () => {
    const onSubmit = vi.fn();
    render(<Harness onSubmit={onSubmit} />);

    await userEvent.type(field("Complemento (opcional)"), "Sala 2");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    for (const message of [
      "Informe o CEP.",
      "Informe a rua.",
      "Informe o número. Use S/N se não houver.",
      "Informe o bairro.",
      "Escolha a UF.",
      "Informe o município.",
      "Informe o código IBGE do município.",
    ]) {
      expect(await screen.findByText(message)).toBeInTheDocument();
    }
    expect(field("CEP")).toHaveAttribute("aria-invalid", "true");
    expect(onSubmit).not.toHaveBeenCalled();
  });

  it("checks the CEP and the IBGE code", async () => {
    render(<Harness required onSubmit={vi.fn()} />);

    await userEvent.type(field("CEP"), "1750");
    await userEvent.type(field("Código IBGE do município"), "352900");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    expect(await screen.findByText("CEP inválido. Use 8 números.")).toBeInTheDocument();
    expect(screen.getByText("Código IBGE inválido. Use 7 números.")).toBeInTheDocument();
  });

  it("asks for the address when the form requires it", async () => {
    render(<Harness required onSubmit={vi.fn()} />);

    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    expect(await screen.findByText("Informe o CEP.")).toBeInTheDocument();
  });

  it("sends the address as the API takes it", async () => {
    const onSubmit = vi.fn();
    render(<Harness onSubmit={onSubmit} />);

    await fillAddress();
    expect(field("CEP")).toHaveValue("17500-000");
    expect(field("Código IBGE do município")).toHaveValue("3529005");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    await waitFor(() =>
      expect(onSubmit).toHaveBeenCalledWith({
        address: {
          zip: "17500000",
          street: "Rua das Flores",
          number: "S/N",
          complement: null,
          district: "Centro",
          state: "SP",
          city: "Marília",
          city_code: "3529005",
        },
      }),
    );
  });

  it("shows a saved address and puts the API's message under its field", async () => {
    const onSubmit = vi.fn(() =>
      Promise.reject(
        new ApiError({ status: 422, code: "invalid", message: "A rua tem caracteres inválidos.", field: "address.street" }),
      ),
    );
    render(
      <Harness
        onSubmit={onSubmit}
        defaults={addressFormValues({
          zip: "17500000",
          street: "Rua das Flores",
          number: "10",
          complement: null,
          district: "Centro",
          state: "SP",
          city: "Marília",
          city_code: "3529005",
        })}
      />,
    );

    expect(screen.getByRole("combobox", { name: "UF" })).toHaveTextContent("SP · São Paulo");
    expect(field("Complemento (opcional)")).toHaveValue("");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    expect(await screen.findByText("A rua tem caracteres inválidos.")).toBeInTheDocument();
    await waitFor(() => expect(field("Rua")).toHaveFocus());
  });
});
