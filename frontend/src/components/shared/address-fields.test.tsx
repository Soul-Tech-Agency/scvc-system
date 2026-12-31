import { zodResolver } from "@hookform/resolvers/zod";
import { screen, waitFor } from "@testing-library/react";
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
import { seriousAxeViolations } from "@/test/axe";
import { renderWithProviders as render } from "@/test/render";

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

const cityField = () => screen.getByRole("combobox", { name: "Município" });
const typeInstead = () => userEvent.click(screen.getByRole("button", { name: "Digitar o município e o código" }));

async function chooseState(option: string) {
  await userEvent.click(screen.getByRole("combobox", { name: "UF" }));
  await userEvent.click(screen.getByRole("option", { name: option }));
}

async function searchCity(name: string) {
  await userEvent.click(cityField());
  await userEvent.type(await screen.findByRole("combobox", { name: "Buscar município" }), name);
}

const saved: AddressFormValues = addressFormValues({
  zip: "17500000",
  street: "Rua das Flores",
  number: "10",
  complement: null,
  district: "Centro",
  state: "SP",
  city: "Marília",
  city_code: "3529005",
});

async function fillAddress() {
  await userEvent.type(field("CEP"), "17500000");
  await userEvent.type(field("Rua"), " Rua das Flores ");
  await userEvent.type(field("Número"), "S/N");
  await userEvent.type(field("Bairro"), "Centro");
  await chooseState("SP · São Paulo");
}

describe("AddressFields", { timeout: 30_000 }, () => {
  it("labels every field and marks only the complemento as optional", () => {
    render(<Harness onSubmit={vi.fn()} />);

    for (const label of ["CEP", "Rua", "Número", "Bairro"]) {
      expect(field(label)).toBeInTheDocument();
    }
    expect(field("Complemento (opcional)")).toBeInTheDocument();
    expect(screen.getByRole("combobox", { name: "UF" })).toBeInTheDocument();
    expect(field("Rua")).toHaveAttribute("autocomplete", "address-line1");
    expect(cityField()).toBeDisabled();
    expect(cityField()).toHaveAccessibleDescription("Escolha a UF primeiro.");
  });

  it("tells a screen reader how many cities there are, not how many are drawn", async () => {
    render(<Harness onSubmit={vi.fn()} />);
    await chooseState("SP · São Paulo");
    await userEvent.click(cityField());

    const all = (await screen.findAllByRole("option")).length;
    expect(all).toBeGreaterThanOrEqual(50);
    expect(await screen.findByText("645 municípios")).toBeInTheDocument();
    await userEvent.type(screen.getByRole("combobox", { name: "Buscar município" }), "Marilia");
    expect(await screen.findByText("1 município")).toBeInTheDocument();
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
      "Escolha o município.",
    ]) {
      expect(await screen.findByText(message)).toBeInTheDocument();
    }
    expect(field("CEP")).toHaveAttribute("aria-invalid", "true");
    expect(onSubmit).not.toHaveBeenCalled();
  });

  it("checks the CEP and the IBGE code", async () => {
    render(<Harness required onSubmit={vi.fn()} />);

    await userEvent.type(field("CEP"), "1750");
    await typeInstead();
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

  it.each([
    [
      "chosen from the list",
      async () => {
        await searchCity("marilia");
        await userEvent.click(await screen.findByRole("option", { name: "Marília · SP" }));
        expect(cityField()).toHaveTextContent("Marília");
      },
    ],
    [
      "typed with its code",
      async () => {
        await typeInstead();
        expect(field("Município")).toHaveFocus();
        await userEvent.type(field("Município"), "Marília");
        await userEvent.type(field("Código IBGE do município"), "35-29005x");
        expect(field("Código IBGE do município")).toHaveValue("3529005");
      },
    ],
  ])("sends the address as the API takes it, with the city %s", async (_way, fillCity) => {
    const onSubmit = vi.fn();
    render(<Harness onSubmit={onSubmit} />);

    await fillAddress();
    await fillCity();
    expect(field("CEP")).toHaveValue("17500-000");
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
        defaults={saved}
      />,
    );

    expect(screen.getByRole("combobox", { name: "UF" })).toHaveTextContent("SP · São Paulo");
    expect(field("Complemento (opcional)")).toHaveValue("");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    expect(await screen.findByText("A rua tem caracteres inválidos.")).toBeInTheDocument();
    await waitFor(() => expect(field("Rua")).toHaveFocus());
  });

  it("chooses with the keyboard, and has no accessibility violation while it is open", async () => {
    render(<Harness onSubmit={vi.fn()} />);
    await chooseState("RO · Rondônia");
    cityField().focus();
    await userEvent.keyboard("{Enter}");
    await userEvent.type(await screen.findByRole("combobox", { name: "Buscar município" }), "ji parana");

    expect(await screen.findByRole("option", { name: "Ji-Paraná · RO" })).toBeInTheDocument();
    expect(await seriousAxeViolations()).toEqual([]);
    await userEvent.keyboard("{Enter}");

    await waitFor(() => expect(cityField()).toHaveTextContent("Ji-Paraná"));
    await waitFor(() => expect(cityField()).toHaveFocus());
  });

  it("says that the state has no city of that name, and how to type it", async () => {
    render(<Harness onSubmit={vi.fn()} />);
    await chooseState("SP · São Paulo");
    await searchCity("xyz");

    expect(await screen.findByText("Nenhum município de SP · São Paulo com esse nome.")).toBeInTheDocument();
    expect(screen.getByText("Feche e use “Digitar o município e o código”.")).toBeInTheDocument();
  });

  it("empties the city when the state changes, and asks for another", async () => {
    const onSubmit = vi.fn();
    render(<Harness onSubmit={onSubmit} defaults={saved} />);

    await chooseState("PR · Paraná");
    expect(cityField()).toHaveTextContent("Escolha o município");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    await waitFor(() => expect(cityField()).toHaveAccessibleDescription("Escolha o município."));
    expect(onSubmit).not.toHaveBeenCalled();
  });

  it("keeps a saved city that isn't in the list", async () => {
    const onSubmit = vi.fn();
    render(<Harness onSubmit={onSubmit} defaults={{ ...saved, city: "Vila Antiga", city_code: "3599999" }} />);

    expect(cityField()).toHaveTextContent("Vila Antiga");
    await userEvent.click(cityField());
    await screen.findByRole("option", { name: "Adamantina · SP" });
    await userEvent.keyboard("{Escape}");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    await waitFor(() => expect(onSubmit).toHaveBeenCalled());
    expect(onSubmit.mock.calls[0][0]).toMatchObject({ address: { city: "Vila Antiga", city_code: "3599999" } });
  });

  it("puts the API's message about the code under the city, and focuses it", async () => {
    const refusal = new ApiError({
      status: 422,
      code: "invalid",
      message: "Código do município inválido.",
      field: "address.city_code",
    });
    render(<Harness onSubmit={() => Promise.reject(refusal)} defaults={saved} />);
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    await waitFor(() => expect(cityField()).toHaveAccessibleDescription("Código do município inválido."));
    await waitFor(() => expect(cityField()).toHaveFocus());
  });
});
