import { zodResolver } from "@hookform/resolvers/zod";
import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useForm } from "react-hook-form";
import { describe, expect, it, vi } from "vitest";
import { z } from "zod";

import { Input } from "@/components/ui/input";
import {
  ApiError,
  INTERNAL_ERROR_MESSAGE,
  NETWORK_ERROR_MESSAGE,
  networkError,
} from "@/lib/api/api-error";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { notify } from "@/lib/notify";

import { Form } from "./form";
import { FormField } from "./form-field";
import { SubmitButton } from "./submit-button";

const schema = z.object({
  name: z.string().trim().min(1, { error: "Informe o nome." }),
  document: z.string().min(1, { error: "Informe um CPF ou CNPJ." }),
  address: z.object({ zip: z.string() }),
});

type Values = z.input<typeof schema>;

function Screen({
  onSubmit,
  apiErrors,
}: {
  onSubmit: (values: Values) => unknown;
  apiErrors?: ApiErrorOptions<Values>;
}) {
  const form = useForm<Values>({
    resolver: zodResolver(schema),
    mode: "onTouched",
    defaultValues: { name: "", document: "", address: { zip: "" } },
  });
  return (
    <Form form={form} onSubmit={onSubmit} apiErrors={apiErrors}>
      <FormField
        control={form.control}
        name="name"
        label="Nome"
        render={({ field, controlProps }) => <Input {...field} {...controlProps} />}
      />
      <FormField
        control={form.control}
        name="document"
        label="CPF ou CNPJ"
        render={({ field, controlProps }) => <Input {...field} {...controlProps} />}
      />
      <FormField
        control={form.control}
        name="address.zip"
        label="CEP"
        optional
        render={({ field, controlProps }) => <Input {...field} {...controlProps} />}
      />
      <SubmitButton pendingLabel="Salvando…">Salvar</SubmitButton>
    </Form>
  );
}

async function fillAndSubmit() {
  await userEvent.type(screen.getByRole("textbox", { name: "Nome" }), "Maria");
  await userEvent.type(screen.getByRole("textbox", { name: "CPF ou CNPJ" }), "52998224725");
  await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
}

function failing(error: unknown) {
  return vi.fn().mockRejectedValue(error);
}

const apiError = (status: number, code: string, message: string, field: string | null = null) =>
  new ApiError({ status, code, message, field });

describe("a form and the errors of the API: a toast, with what was typed kept", () => {
  it.each([
    [apiError(400, "bad_request", "O corpo da requisição é inválido.")],
    [apiError(403, "forbidden", "Você não tem permissão para esta ação.")],
    [apiError(404, "not_found", "Registro não encontrado.")],
    [apiError(409, "conflict", "Este registro já existe ou foi alterado por outra pessoa.")],
    [apiError(409, "partner_document_in_use", "Já existe um parceiro com este documento.")],
    [apiError(422, "last_owner", "A companhia precisa ter pelo menos um dono.")],
    [apiError(429, "too_many_requests", "Muitas tentativas. Aguarde um minuto.")],
    [apiError(500, "internal", INTERNAL_ERROR_MESSAGE)],
    [apiError(502, "gateway_error", "O serviço de notas não respondeu.")],
    [networkError()],
  ])("shows the message of %j in a toast", async (error) => {
    const toast = vi.spyOn(notify, "error").mockImplementation(() => 1);
    render(<Screen onSubmit={failing(error)} />);

    await fillAndSubmit();

    await waitFor(() => expect(toast).toHaveBeenCalledTimes(1));
    expect(toast).toHaveBeenCalledWith(error.message);
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
    expect(screen.getByRole("textbox", { name: "Nome" })).toHaveValue("Maria");
    expect(screen.getByRole("textbox", { name: "CPF ou CNPJ" })).toHaveValue("52998224725");
    expect(screen.getByRole("button", { name: "Salvar" })).toBeEnabled();
    expect(screen.getByRole("textbox", { name: "Nome" })).toBeEnabled();
  });

  it("says the network text when the request never got an answer", async () => {
    const toast = vi.spyOn(notify, "error").mockImplementation(() => 1);
    render(<Screen onSubmit={failing(networkError())} />);

    await fillAndSubmit();

    await waitFor(() => expect(toast).toHaveBeenCalledWith(NETWORK_ERROR_MESSAGE));
  });

  it("says the internal error text for a failure that is not from the API", async () => {
    const toast = vi.spyOn(notify, "error").mockImplementation(() => 1);
    render(<Screen onSubmit={failing(new TypeError("Failed to fetch"))} />);

    await fillAndSubmit();

    await waitFor(() => expect(toast).toHaveBeenCalledWith(INTERNAL_ERROR_MESSAGE));
  });

  it("leaves a 401 to the session handling: no toast, no alert, the typed text stays", async () => {
    const toast = vi.spyOn(notify, "error").mockImplementation(() => 1);
    const onSubmit = failing(apiError(401, "unauthenticated", "Sua sessão terminou. Entre de novo para continuar."));
    render(<Screen onSubmit={onSubmit} />);

    await fillAndSubmit();

    await waitFor(() => expect(onSubmit).toHaveBeenCalled());
    await waitFor(() => expect(screen.getByRole("button", { name: "Salvar" })).toBeEnabled());
    expect(toast).not.toHaveBeenCalled();
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
    expect(screen.getByRole("textbox", { name: "Nome" })).toHaveValue("Maria");
  });

  it("can be sent again after a failure, and shows no leftover message after it works", async () => {
    vi.spyOn(notify, "error").mockImplementation(() => 1);
    const onSubmit = vi
      .fn()
      .mockRejectedValueOnce(apiError(422, "invalid", "Confira a companhia.", "company"))
      .mockResolvedValueOnce(undefined);
    render(<Screen onSubmit={onSubmit} />);

    await fillAndSubmit();
    expect(await screen.findByRole("alert")).toHaveTextContent("Confira a companhia.");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    await waitFor(() => expect(onSubmit).toHaveBeenCalledTimes(2));
    await waitFor(() => expect(screen.queryByRole("alert")).not.toBeInTheDocument());
  });
});

describe("a form and a 422 invalid", () => {
  it("puts the message on the field, marks it invalid, and focuses it", async () => {
    const onSubmit = failing(apiError(422, "invalid", "Este CPF ou CNPJ já está cadastrado.", "document"));
    render(<Screen onSubmit={onSubmit} />);

    await fillAndSubmit();

    const document = screen.getByRole("textbox", { name: "CPF ou CNPJ" });
    await waitFor(() => expect(document).toHaveFocus());
    expect(document).toHaveAccessibleDescription("Este CPF ou CNPJ já está cadastrado.");
    expect(document).toHaveAttribute("aria-invalid", "true");
    expect(document).toHaveValue("52998224725");
    expect(screen.getByRole("alert")).toHaveTextContent("Este CPF ou CNPJ já está cadastrado.");
  });

  it("finds a field inside a group by its dotted name", async () => {
    const onSubmit = failing(apiError(422, "invalid", "O CEP deve ter 8 números.", "address.zip"));
    render(<Screen onSubmit={onSubmit} />);

    await fillAndSubmit();

    const zip = screen.getByRole("textbox", { name: "CEP (opcional)" });
    await waitFor(() => expect(zip).toHaveFocus());
    expect(zip).toHaveAccessibleDescription("O CEP deve ter 8 números.");
  });

  it("maps the API's field name to the form's", async () => {
    const onSubmit = failing(apiError(422, "invalid", "O CEP deve ter 8 números.", "zip"));
    render(<Screen onSubmit={onSubmit} apiErrors={{ fields: { zip: "address.zip" } }} />);

    await fillAndSubmit();

    await waitFor(() =>
      expect(screen.getByRole("textbox", { name: "CEP (opcional)" })).toHaveAccessibleDescription(
        "O CEP deve ter 8 números.",
      ),
    );
  });

  it("puts the message of a field the form lacks in the form's alert, and leaves the focus alone", async () => {
    const onSubmit = failing(apiError(422, "invalid", "Confira a companhia.", "company"));
    render(<Screen onSubmit={onSubmit} />);

    await fillAndSubmit();

    expect(await screen.findByRole("alert")).toHaveTextContent("Confira a companhia.");
    expect(screen.getByRole("textbox", { name: "Nome" })).not.toHaveAttribute("aria-invalid");
  });

  it("puts a 422 invalid without a field in the form's alert", async () => {
    const onSubmit = failing(apiError(422, "invalid", "Os dados não conferem.", null));
    render(<Screen onSubmit={onSubmit} />);

    await fillAndSubmit();

    expect(await screen.findByRole("alert")).toHaveTextContent("Os dados não conferem.");
  });

  it("clears the field's message when the person changes the value", async () => {
    const onSubmit = failing(apiError(422, "invalid", "Este CPF ou CNPJ já está cadastrado.", "document"));
    render(<Screen onSubmit={onSubmit} />);
    await fillAndSubmit();
    const document = screen.getByRole("textbox", { name: "CPF ou CNPJ" });
    await waitFor(() => expect(document).toHaveAttribute("aria-invalid", "true"));

    await userEvent.type(document, "0");

    await waitFor(() => expect(document).not.toHaveAttribute("aria-invalid"));
  });

  it("does not treat the same status with another code as a field error", async () => {
    const toast = vi.spyOn(notify, "error").mockImplementation(() => 1);
    const onSubmit = failing(apiError(422, "user_not_found", "Nenhuma conta confirmada com este e-mail ou telefone."));
    render(<Screen onSubmit={onSubmit} />);

    await fillAndSubmit();

    await waitFor(() => expect(toast).toHaveBeenCalledWith("Nenhuma conta confirmada com este e-mail ou telefone."));
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  });
});

describe("a form and the codes a screen routes", () => {
  it("sends a duplicate code to its field and focuses it", async () => {
    const onSubmit = failing(apiError(409, "document_in_use", "Este documento já está em uso por outra conta."));
    render(<Screen onSubmit={onSubmit} apiErrors={{ codes: { document_in_use: "document" } }} />);

    await fillAndSubmit();

    const document = screen.getByRole("textbox", { name: "CPF ou CNPJ" });
    await waitFor(() => expect(document).toHaveFocus());
    expect(document).toHaveAccessibleDescription("Este documento já está em uso por outra conta.");
  });

  it("sends a named code to the form's alert, announced as an alert", async () => {
    const toast = vi.spyOn(notify, "error").mockImplementation(() => 1);
    const onSubmit = failing(apiError(422, "last_owner", "A companhia precisa ter pelo menos um dono."));
    render(<Screen onSubmit={onSubmit} apiErrors={{ codes: { last_owner: "alert" } }} />);

    await fillAndSubmit();

    expect(await screen.findByRole("alert")).toHaveTextContent("A companhia precisa ter pelo menos um dono.");
    expect(toast).not.toHaveBeenCalled();
  });

  it("lets a named code stay silent when the screen handles it", async () => {
    const toast = vi.spyOn(notify, "error").mockImplementation(() => 1);
    const onSubmit = failing(apiError(409, "conflict", "Este registro foi alterado."));
    render(<Screen onSubmit={onSubmit} apiErrors={{ codes: { conflict: "none" } }} />);

    await fillAndSubmit();

    await waitFor(() => expect(onSubmit).toHaveBeenCalled());
    expect(toast).not.toHaveBeenCalled();
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  });
});

describe("leaving a form that has unsaved changes", () => {
  function beforeUnloadPrevented(): boolean {
    const event = new Event("beforeunload", { cancelable: true });
    window.dispatchEvent(event);
    return event.defaultPrevented;
  }

  it("asks the browser to warn once something was typed, and not before", async () => {
    render(<Screen onSubmit={vi.fn()} />);
    expect(beforeUnloadPrevented()).toBe(false);

    await userEvent.type(screen.getByRole("textbox", { name: "Nome" }), "M");

    expect(beforeUnloadPrevented()).toBe(true);
  });

  it("stops warning once the form was saved", async () => {
    render(<Screen onSubmit={vi.fn().mockResolvedValue(undefined)} />);

    await fillAndSubmit();

    await waitFor(() => expect(beforeUnloadPrevented()).toBe(false));
  });

  it("warns again when the person keeps editing after a save that stayed on the page", async () => {
    render(<Screen onSubmit={vi.fn().mockResolvedValue(undefined)} />);
    await fillAndSubmit();
    await waitFor(() => expect(beforeUnloadPrevented()).toBe(false));

    await userEvent.type(screen.getByRole("textbox", { name: "Nome" }), " da Silva");

    expect(beforeUnloadPrevented()).toBe(true);
  });

  it("keeps warning after a failed save", async () => {
    vi.spyOn(notify, "error").mockImplementation(() => 1);
    render(<Screen onSubmit={failing(apiError(500, "internal", INTERNAL_ERROR_MESSAGE))} />);

    await fillAndSubmit();

    await waitFor(() => expect(screen.getByRole("button", { name: "Salvar" })).toBeEnabled());
    expect(beforeUnloadPrevented()).toBe(true);
  });

  it("removes the warning when the form leaves the screen", async () => {
    const { unmount } = render(<Screen onSubmit={vi.fn()} />);
    await userEvent.type(screen.getByRole("textbox", { name: "Nome" }), "M");
    expect(beforeUnloadPrevented()).toBe(true);

    unmount();

    expect(beforeUnloadPrevented()).toBe(false);
  });
});

describe("the keyboard after the form's alert shows an API error", () => {
  it("moves the focus to the alert", async () => {
    render(
      <Screen
        onSubmit={failing(new ApiError({ status: 422, code: "invalid", message: "Confira a companhia.", field: "company" }))}
      />,
    );

    await fillAndSubmit();

    await waitFor(() => expect(screen.getByRole("alert")).toHaveFocus());
  });
});
