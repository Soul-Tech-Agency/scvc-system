import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useForm } from "react-hook-form";
import { expect, it, vi } from "vitest";

import { EMPTY_ADDRESS, type AddressFormValues } from "@/lib/form-schemas";
import { renderWithProviders } from "@/test/render";

import { AddressFields } from "./address-fields";
import { Form } from "./form";
import { SubmitButton } from "./submit-button";

vi.mock("@/lib/ibge-cities.json", () => {
  throw new Error("offline");
});

function Harness({ onSubmit }: { onSubmit: (values: { address: AddressFormValues }) => void }) {
  const form = useForm<{ address: AddressFormValues }>({ defaultValues: { address: { ...EMPTY_ADDRESS, state: "SP" } } });
  return (
    <Form form={form} onSubmit={onSubmit}>
      <AddressFields control={form.control} name="address" />
      <SubmitButton pendingLabel="Salvando…">Salvar</SubmitButton>
    </Form>
  );
}

it("never blocks the form when the list can't be downloaded: the city is typed", async () => {
  const onSubmit = vi.fn();
  renderWithProviders(<Harness onSubmit={onSubmit} />);

  await userEvent.click(screen.getByRole("combobox", { name: "Município" }));
  expect(await screen.findByRole("option", { name: "Não foi possível carregar. Tentar de novo." })).toBeInTheDocument();
  expect(screen.getByText("Feche e use “Digitar o município e o código”.")).toBeInTheDocument();
  await userEvent.keyboard("{Escape}");

  await userEvent.click(screen.getByRole("button", { name: "Digitar o município e o código" }));
  await userEvent.type(screen.getByRole("textbox", { name: "Município" }), "Marília");
  await userEvent.type(screen.getByRole("textbox", { name: "Código IBGE do município" }), "3529005");
  await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

  await waitFor(() => expect(onSubmit).toHaveBeenCalled());
  expect(onSubmit.mock.calls[0][0]).toMatchObject({ address: { city: "Marília", city_code: "3529005" } });
});
