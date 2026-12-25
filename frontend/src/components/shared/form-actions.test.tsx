import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import type { ReactNode } from "react";
import { FormProvider, useForm } from "react-hook-form";
import { describe, expect, it } from "vitest";

import { FormActions } from "./form-actions";

function Harness({ children }: { children: ReactNode }) {
  const form = useForm({ defaultValues: { name: "" } });
  return (
    <FormProvider {...form}>
      <form>
        <input aria-label="Nome" {...form.register("name")} />
        {children}
      </form>
    </FormProvider>
  );
}

describe("FormActions", () => {
  it("keeps the bar without a summary as it was", () => {
    render(
      <Harness>
        <FormActions submitLabel="Salvar" pendingLabel="Salvando…" onCancel={() => undefined} />
      </Harness>,
    );
    const bar = screen.getByRole("button", { name: "Salvar" }).closest("[data-slot='form-actions']");
    expect(bar).toHaveClass("md:justify-end");
    expect(bar).not.toHaveClass("sticky");
  });

  it("shows the summary beside the buttons in a bar sticky on every width", () => {
    render(
      <Harness>
        <FormActions
          submitLabel="Vincular 2 tickets"
          pendingLabel="Vinculando…"
          onCancel={() => undefined}
          summary={<p>2 selecionados</p>}
        />
      </Harness>,
    );
    const bar = screen.getByText("2 selecionados").closest("[data-slot='form-actions']");
    expect(bar).toHaveClass("sticky");
    expect(bar).toContainElement(screen.getByRole("button", { name: "Vincular 2 tickets" }));
    expect(bar).toContainElement(screen.getByRole("button", { name: "Cancelar" }));
  });

  it("sticks on a phone only while the form is dirty when asked to", async () => {
    const user = userEvent.setup();
    render(
      <Harness>
        <FormActions submitLabel="Salvar" pendingLabel="Salvando…" onCancel={() => undefined} stickyWhenDirty />
      </Harness>,
    );
    const bar = () => screen.getByRole("button", { name: "Salvar" }).closest("[data-slot='form-actions']");
    expect(bar()).not.toHaveClass("max-md:sticky");
    expect(bar()).not.toHaveAttribute("data-bottom-actions");
    await user.type(screen.getByRole("textbox", { name: "Nome" }), "Portão");
    expect(bar()).toHaveClass("max-md:sticky");
    expect(bar()).toHaveAttribute("data-bottom-actions");
  });

  it("sticks on a phone always by default", () => {
    render(
      <Harness>
        <FormActions submitLabel="Salvar" pendingLabel="Salvando…" onCancel={() => undefined} />
      </Harness>,
    );
    expect(screen.getByRole("button", { name: "Salvar" }).closest("[data-slot='form-actions']")).toHaveClass("max-md:sticky");
  });
});
