import { zodResolver } from "@hookform/resolvers/zod";
import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { NuqsTestingAdapter } from "nuqs/adapters/testing";
import { Controller, useForm } from "react-hook-form";
import { describe, expect, it, vi } from "vitest";
import { z } from "zod";

import { Input } from "@/components/ui/input";
import { RadioGroup, RadioGroupItem } from "@/components/ui/radio-group";
import { notify } from "@/lib/notify";
import { renderInCompany } from "@/test/render";

import { FormField } from "./form-field";
import { StepForm, type StepDefinition } from "./step-form";

const schema = z.object({
  kind: z.enum(["in", "out"], { error: "Escolha o tipo." }).nullable().refine((value) => value !== null, {
    error: "Escolha o tipo.",
  }),
  amount: z.string().trim().min(1, { error: "Informe o valor." }),
});

type Values = z.input<typeof schema>;

type HarnessProps = {
  mode?: "steps" | "page";
  onSave?: () => unknown;
  submitDisabled?: boolean;
  withAnother?: boolean;
};

function Harness({ mode = "steps", onSave = vi.fn(), submitDisabled, withAnother = false }: HarnessProps) {
  const form = useForm<Values>({
    resolver: zodResolver(schema),
    mode: "onTouched",
    defaultValues: { kind: null, amount: "" },
  });
  const steps: StepDefinition<Values>[] = [
    {
      id: "tipo",
      title: "Tipo",
      fields: ["kind"],
      render: () => (
        <Controller
          control={form.control}
          name="kind"
          render={({ field, fieldState }) => (
            <div>
              <RadioGroup
                aria-label="Tipo do movimento"
                value={field.value ?? ""}
                onValueChange={field.onChange}
                aria-invalid={fieldState.error ? true : undefined}
              >
                <div className="flex items-center gap-2">
                  <RadioGroupItem id="kind-in" value="in" aria-invalid={fieldState.error ? true : undefined} />
                  <label htmlFor="kind-in">Entrada</label>
                </div>
                <div className="flex items-center gap-2">
                  <RadioGroupItem id="kind-out" value="out" aria-invalid={fieldState.error ? true : undefined} />
                  <label htmlFor="kind-out">Saída</label>
                </div>
              </RadioGroup>
              {fieldState.error ? <p>{fieldState.error.message}</p> : null}
            </div>
          )}
        />
      ),
    },
    {
      id: "valor",
      title: "Valor",
      fields: ["amount"],
      render: () => (
        <FormField
          control={form.control}
          name="amount"
          label="Valor"
          render={({ field, controlProps }) => <Input {...field} {...controlProps} />}
        />
      ),
    },
  ];
  return (
    <>
      <p id="motivo">O período está fechado.</p>
      <StepForm
        form={form}
        steps={steps}
        mode={mode}
        formId="movimento-teste"
        draftVersion={1}
        submitLabel={mode === "page" ? "Salvar" : "Registrar movimento"}
        pendingLabel="Registrando…"
        submitDisabled={submitDisabled}
        submitDescribedBy={submitDisabled ? "motivo" : undefined}
        another={
          withAnother
            ? { label: "Registrar e adicionar outro", announcement: "Movimento registrado. Formulário limpo." }
            : undefined
        }
        onCancel={vi.fn()}
        onSubmit={async () => {
          await onSave();
        }}
      />
    </>
  );
}

function renderHarness(props: HarnessProps = {}) {
  return renderInCompany(
    <NuqsTestingAdapter hasMemory>
      <Harness {...props} />
    </NuqsTestingAdapter>,
  );
}

const heading = (name: string) => screen.findByRole("heading", { level: 2, name });

describe("StepForm, Enter on a radio", () => {
  it("does what the primary button does, checking the step and then continuing", async () => {
    renderHarness();
    await heading("Tipo");
    const entrada = screen.getByRole("radio", { name: "Entrada" });
    entrada.focus();

    await userEvent.keyboard("{Enter}");

    expect(await screen.findByText("Escolha o tipo.")).toBeInTheDocument();
    expect(screen.getByRole("heading", { level: 2 })).toHaveTextContent("Tipo");

    await userEvent.click(entrada);
    await userEvent.keyboard("{Enter}");

    await heading("Valor");
  });
});

describe("StepForm, a primary button the screen disables", () => {
  it("disables the step's primary button and says why", async () => {
    renderHarness({ submitDisabled: true });
    await heading("Tipo");

    const next = screen.getByRole("button", { name: "Continuar" });
    expect(next).toBeDisabled();
    expect(next).toHaveAccessibleDescription("O período está fechado.");
  });

  it("disables both buttons of adicionar outro too, on a desktop and on a phone, and says why", async () => {
    const onSave = vi.fn();
    const { rerender } = renderHarness({ withAnother: true, onSave });
    await heading("Tipo");
    await userEvent.click(screen.getByRole("radio", { name: "Entrada" }));
    await userEvent.keyboard("{Enter}");
    await heading("Valor");

    rerender(
      <NuqsTestingAdapter hasMemory>
        <Harness withAnother onSave={onSave} submitDisabled />
      </NuqsTestingAdapter>,
    );

    const another = screen.getAllByRole("button", { name: "Registrar e adicionar outro" });
    expect(another).toHaveLength(2);
    for (const button of another) {
      expect(button).toBeDisabled();
      expect(button).toHaveAccessibleDescription("O período está fechado.");
    }
    expect(screen.getByRole("button", { name: "Registrar movimento" })).toBeDisabled();
    await userEvent.type(screen.getByRole("textbox", { name: "Valor" }), "10{Enter}");
    expect(onSave).not.toHaveBeenCalled();
  });

  it("does not continue on Enter in a radio while the screen keeps the primary button disabled", async () => {
    renderHarness({ submitDisabled: true });
    await heading("Tipo");
    await userEvent.click(screen.getByRole("radio", { name: "Entrada" }));

    await userEvent.keyboard("{Enter}");
    await new Promise((resolve) => setTimeout(resolve, 200));

    expect(screen.getByRole("heading", { level: 2 })).toHaveTextContent("Tipo");
    expect(screen.queryByText("Escolha o tipo.")).not.toBeInTheDocument();
  });

  it("disables Salvar of the edit page and says why", async () => {
    renderHarness({ mode: "page", submitDisabled: true });

    const save = await screen.findByRole("button", { name: "Salvar" });
    expect(save).toBeDisabled();
    expect(save).toHaveAccessibleDescription("O período está fechado.");
  });
});

describe("StepForm, focus after a failed save", () => {
  it("returns focus to the saving button when the error is a toast", async () => {
    const toast = vi.spyOn(notify, "error").mockReturnValue(1);
    renderHarness({ onSave: vi.fn().mockRejectedValue(new TypeError("Failed to fetch")) });
    await heading("Tipo");
    await userEvent.click(screen.getByRole("radio", { name: "Saída" }));
    await userEvent.click(screen.getByRole("button", { name: "Continuar" }));
    await heading("Valor");
    await userEvent.type(screen.getByRole("textbox", { name: "Valor" }), "10");

    await userEvent.click(screen.getByRole("button", { name: "Registrar movimento" }));

    await waitFor(() => expect(toast).toHaveBeenCalled());
    await waitFor(() => expect(screen.getByRole("button", { name: "Registrar movimento" })).toHaveFocus());
    expect(screen.getByRole("textbox", { name: "Valor" })).toHaveValue("10");
  });
});
