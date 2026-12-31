import { zodResolver } from "@hookform/resolvers/zod";
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { Controller, useForm } from "react-hook-form";
import { describe, expect, it, vi } from "vitest";
import { z } from "zod";

import { renderWithProviders } from "@/test/render";
import { setViewportWidth } from "@/test/match-media";

import { Form } from "./form";
import { FormField } from "./form-field";
import { PermissionsField, permissionRows, type PermissionsFieldProps } from "./permissions-field";
import { SubmitButton } from "./submit-button";

const CATALOG = [
  "partner:read",
  "partner:create",
  "partner:update",
  "partner:delete",
  "company:update",
  "movement:read",
  "movement:create",
  "integration_key:read",
  "integration_key:delete",
  "new_thing:read",
];

function Controlled(props: Partial<PermissionsFieldProps> & { initial?: string[] }) {
  const { initial = [], catalog = CATALOG, ...rest } = props;
  const [value, setValue] = useState<string[]>(initial);
  return (
    <>
      <PermissionsField catalog={catalog} value={value} onChange={setValue} {...rest} />
      <output>{value.join(",")}</output>
    </>
  );
}

const output = () => screen.getByRole("status");

describe("permissionRows", () => {
  it("orders resources as the design system lists them, unknown ones last, and drops excluded ones", () => {
    expect(permissionRows(CATALOG, ["integration_key"]).map((row) => row.resource)).toEqual([
      "company",
      "partner",
      "movement",
      "new_thing",
    ]);
  });

  it("never makes a row of the two codes of each person's pay, nor marks them with Marcar tudo", async () => {
    const catalog = ["title:read", "title_without_salary:read", "salary:read"];
    renderWithProviders(
      <Controlled catalog={catalog} implied={{ "title:read": ["title_without_salary:read", "salary:read"] }} />,
    );

    expect(permissionRows(catalog).map((row) => row.resource)).toEqual(["title"]);
    await userEvent.click(screen.getByRole("button", { name: "Marcar tudo" }));
    expect(output().textContent).toBe("title:read");
    expect(screen.getByRole("checkbox", { name: "Ver Contas a pagar e a receber" })).toBeChecked();
  });
});

describe("PermissionsField", () => {
  it("is a fieldset with a legend, pt-BR labels, and a dash where an action does not exist", () => {
    renderWithProviders(<Controlled />);

    expect(screen.getByRole("group", { name: "Permissões" })).toBeInTheDocument();
    const company = screen.getByRole("row", { name: /Dados da companhia/ });
    expect(within(company).getAllByText("não existe")).toHaveLength(3);
    expect(within(company).getByRole("checkbox", { name: "Editar Dados da companhia" })).toBeInTheDocument();
    expect(screen.getByRole("checkbox", { name: "Revogar Chaves de integração" })).toBeInTheDocument();
    expect(screen.getByRole("rowheader", { name: /new_thing/ })).toBeInTheDocument();
  });

  it("checks one permission at a time", async () => {
    renderWithProviders(<Controlled />);

    await userEvent.click(screen.getByRole("checkbox", { name: "Ver Parceiros" }));

    expect(output()).toHaveTextContent("partner:read");
  });

  it("marks a row and a column", async () => {
    renderWithProviders(<Controlled />);

    await userEvent.click(screen.getByRole("checkbox", { name: "Marcar linha Movimentos" }));
    expect(output()).toHaveTextContent("movement:read,movement:create");
    expect(screen.getByRole("checkbox", { name: "Marcar linha Movimentos" })).toBeChecked();

    await userEvent.click(screen.getByRole("button", { name: "Marcar coluna Ver" }));
    expect(output()).toHaveTextContent(
      "partner:read,movement:read,movement:create,integration_key:read,new_thing:read",
    );
    expect(screen.getByRole("checkbox", { name: "Marcar linha Parceiros" })).toHaveAttribute(
      "data-state",
      "indeterminate",
    );
  });

  it("marks everything and clears", async () => {
    renderWithProviders(<Controlled />);

    await userEvent.click(screen.getByRole("button", { name: "Marcar tudo" }));
    expect(output().textContent?.split(",")).toEqual(CATALOG);

    await userEvent.click(screen.getByRole("button", { name: "Limpar" }));
    expect(output()).toBeEmptyDOMElement();
  });

  it("disables what the editor does not hold and keeps what the member already has", async () => {
    renderWithProviders(
      <Controlled grantable={["partner:read", "partner:create"]} initial={["partner:delete"]} />,
    );

    expect(screen.getByRole("checkbox", { name: "Remover Parceiros" })).toBeDisabled();
    expect(screen.getByRole("checkbox", { name: "Remover Parceiros" })).toBeChecked();
    expect(screen.getByRole("checkbox", { name: "Editar Parceiros" })).toBeDisabled();
    expect(screen.getByRole("group", { name: "Permissões" })).toHaveAccessibleDescription(
      "Você só pode liberar permissões que você mesmo tem.",
    );

    await userEvent.click(screen.getByRole("button", { name: "Limpar" }));
    expect(output()).toHaveTextContent("partner:delete");

    await userEvent.click(screen.getByRole("button", { name: "Marcar tudo" }));
    expect(output()).toHaveTextContent("partner:read,partner:create,partner:delete");
  });

  it("does not show an excluded resource", () => {
    renderWithProviders(<Controlled excludeResources={["integration_key"]} />);

    expect(screen.queryByText("Chaves de integração")).not.toBeInTheDocument();
  });

  it("shows an error from the form", () => {
    renderWithProviders(<Controlled error="Escolha ao menos uma permissão." />);

    expect(screen.getByRole("group", { name: "Permissões" })).toHaveAccessibleDescription(
      "Escolha ao menos uma permissão.",
    );
  });

  it("shows the screen's description under the matrix and describes the group by it", () => {
    renderWithProviders(
      <Controlled
        description="A chave pode fazer só o que estiver marcado."
        error="Escolha ao menos uma permissão."
      />,
    );

    const group = screen.getByRole("group", { name: "Permissões" });
    expect(group).toHaveAccessibleDescription(
      "Escolha ao menos uma permissão. A chave pode fazer só o que estiver marcado.",
    );
    const description = screen.getByText("A chave pode fazer só o que estiver marcado.");
    expect(within(group).getByRole("table").compareDocumentPosition(description)).toBe(
      Node.DOCUMENT_POSITION_FOLLOWING,
    );
  });

  it("shows a block per resource on a phone", async () => {
    setViewportWidth(360);
    renderWithProviders(<Controlled />);

    expect(screen.queryByRole("table")).not.toBeInTheDocument();
    const partners = screen.getByRole("group", { name: "Parceiros" });
    expect(within(partners).getAllByRole("checkbox")).toHaveLength(4);
    await userEvent.click(within(partners).getByText("Criar"));
    expect(output()).toHaveTextContent("partner:create");
  });
});

describe("PermissionsField, keyboard and screen readers", () => {
  it("is toggled with the space bar on each checkbox and announces the mixed state of a row", async () => {
    renderWithProviders(<Controlled />);

    screen.getByRole("checkbox", { name: "Ver Parceiros" }).focus();
    await userEvent.keyboard(" ");

    expect(output()).toHaveTextContent("partner:read");
    expect(screen.getByRole("checkbox", { name: "Marcar linha Parceiros" })).toHaveAttribute(
      "aria-checked",
      "mixed",
    );
    await userEvent.keyboard(" ");
    expect(output()).toBeEmptyDOMElement();
  });

  it("goes through the buttons, then each row left to right, with Tab", async () => {
    renderWithProviders(<Controlled catalog={["partner:read", "partner:create"]} />);

    await userEvent.tab();
    expect(screen.getByRole("button", { name: "Marcar tudo" })).toHaveFocus();
    await userEvent.tab();
    expect(screen.getByRole("button", { name: "Limpar" })).toHaveFocus();
    await userEvent.tab();
    expect(screen.getByRole("button", { name: "Marcar coluna Ver" })).toHaveFocus();
    await userEvent.tab();
    expect(screen.getByRole("button", { name: "Marcar coluna Criar" })).toHaveFocus();
    await userEvent.tab();
    expect(screen.getByRole("button", { name: "Marcar coluna Editar" })).toHaveFocus();
    await userEvent.tab();
    expect(screen.getByRole("button", { name: "Marcar coluna Remover" })).toHaveFocus();
    await userEvent.tab();
    expect(screen.getByRole("checkbox", { name: "Marcar linha Parceiros" })).toHaveFocus();
    await userEvent.tab();
    expect(screen.getByRole("checkbox", { name: "Ver Parceiros" })).toHaveFocus();
  });

  it("gives every checkbox a name made of the action and the resource, with no repeats", () => {
    renderWithProviders(<Controlled />);

    const names = screen.getAllByRole("checkbox").map((checkbox) => checkbox.getAttribute("aria-label"));
    expect(new Set(names).size).toBe(names.length);
    expect(names).toContain("Remover Parceiros");
    expect(names).toContain("Revogar Chaves de integração");
  });

  it("keeps the permissions the catalog does not list, in the order the catalog gives for the rest", async () => {
    renderWithProviders(<Controlled initial={["legacy:read", "partner:update"]} />);

    await userEvent.click(screen.getByRole("checkbox", { name: "Ver Parceiros" }));

    expect(output()).toHaveTextContent("partner:read,partner:update,legacy:read");
  });

  it("disables everything, including the row and column buttons, when the field is disabled", async () => {
    renderWithProviders(<Controlled disabled initial={["partner:read"]} />);

    for (const checkbox of screen.getAllByRole("checkbox")) expect(checkbox).toBeDisabled();
    await userEvent.click(screen.getByRole("button", { name: "Limpar" }));
    await userEvent.click(screen.getByRole("button", { name: "Marcar tudo" }));
    expect(output()).toHaveTextContent("partner:read");
  });

  it("has the legend as the name of the group and no name made of its buttons", () => {
    renderWithProviders(<Controlled />);

    expect(screen.getByRole("group", { name: "Permissões" })).toBeInTheDocument();
    expect(screen.queryByRole("group", { name: /Marcar tudo/ })).not.toBeInTheDocument();
  });

  it("shows a block per resource on a phone with each choice labelled by its action, 44 px high", () => {
    setViewportWidth(360);
    renderWithProviders(<Controlled />);

    const members = screen.getByRole("group", { name: "Parceiros" });
    for (const label of members.querySelectorAll("label")) {
      expect(label).toHaveClass("min-h-11");
    }
    expect(within(members).getByText("Remover")).toBeInTheDocument();
  });
});

describe("PermissionsField in a form", () => {
  function InForm({ onSubmit }: { onSubmit: (value: string[]) => void }) {
    const form = useForm<{ permissions: string[] }>({
      resolver: zodResolver(z.object({ permissions: z.array(z.string()).min(1, { error: "Escolha ao menos uma permissão." }) })),
      defaultValues: { permissions: [] },
    });
    return (
      <Form form={form} onSubmit={(values) => onSubmit(values.permissions)}>
        <FormField
          control={form.control}
          name="permissions"
          label="Permissões do membro"
          hideLabel
          render={({ field }) => (
            <PermissionsField
              catalog={CATALOG}
              value={field.value}
              onChange={field.onChange}
              error={form.formState.errors.permissions?.message}
            />
          )}
        />
        <SubmitButton pendingLabel="Salvando…">Salvar</SubmitButton>
      </Form>
    );
  }

  it("shows the message and describes the group by it when nothing was chosen", async () => {
    renderWithProviders(<InForm onSubmit={vi.fn()} />);

    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    await waitFor(() =>
      expect(screen.getByRole("group", { name: "Permissões" })).toHaveAccessibleDescription(
        "Escolha ao menos uma permissão.",
      ),
    );
  });

  it("moves the focus into the matrix when it is what made the submit fail", async () => {
    renderWithProviders(<InForm onSubmit={vi.fn()} />);

    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    await waitFor(() => expect(screen.getAllByRole("alert").length).toBeGreaterThan(0));
    expect(screen.getByRole("group", { name: "Permissões" }).contains(document.activeElement)).toBe(true);
  });

  it("sends the chosen codes in the catalog's order", async () => {
    const onSubmit = vi.fn();
    renderWithProviders(<InForm onSubmit={onSubmit} />);

    await userEvent.click(screen.getByRole("checkbox", { name: "Criar Parceiros" }));
    await userEvent.click(screen.getByRole("checkbox", { name: "Ver Parceiros" }));
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    await waitFor(() => expect(onSubmit).toHaveBeenCalledWith(["partner:read", "partner:create"]));
  });
});

describe("PermissionsField with the form's ref", () => {
  function WithRef() {
    const form = useForm<{ permissions: string[] }>({
      resolver: zodResolver(z.object({ permissions: z.array(z.string()).min(1, { error: "Escolha ao menos uma permissão." }) })),
      defaultValues: { permissions: [] },
    });
    return (
      <Form form={form} onSubmit={vi.fn()}>
        <Controller
          control={form.control}
          name="permissions"
          render={({ field, fieldState }) => (
            <PermissionsField
              ref={field.ref}
              catalog={CATALOG}
              value={field.value}
              onChange={field.onChange}
              error={fieldState.error?.message}
            />
          )}
        />
        <SubmitButton pendingLabel="Salvando…">Salvar</SubmitButton>
      </Form>
    );
  }

  it("takes the focus on its first checkbox", async () => {
    renderWithProviders(<WithRef />);

    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    await waitFor(() => expect(screen.getAllByRole("checkbox")[0]).toHaveFocus());
  });
});
