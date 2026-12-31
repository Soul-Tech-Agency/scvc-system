import { zodResolver } from "@hookform/resolvers/zod";
import { QueryClient } from "@tanstack/react-query";
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { NuqsTestingAdapter } from "nuqs/adapters/testing";
import { useForm } from "react-hook-form";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { z } from "zod";

import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { accountKeys } from "@/lib/account/keys";
import { draftKey } from "@/lib/drafts";
import { aCompany, aUser } from "@/test/factories";
import { createTestQueryClient, renderInCompany } from "@/test/render";

import { FormField } from "./form-field";
import { StepForm, type StepDefinition } from "./step-form";

const schema = z.object({ first: z.string().min(1), second: z.string().min(1) });
type Values = z.input<typeof schema>;

function Harness({ mode = "steps", announcement }: { mode?: "steps" | "page"; announcement: string | (() => string) }) {
  const form = useForm<Values>({
    resolver: zodResolver(schema),
    defaultValues: { first: "um", second: "" },
    shouldUnregister: false,
  });
  const steps: StepDefinition<Values>[] = [
    {
      id: "um",
      title: "Primeira",
      fields: ["first"],
      sensitive: [{ name: "first", label: "Primeiro" }],
      render: () => (
        <FormField
          control={form.control}
          name="first"
          label="Primeiro"
          render={({ field, controlProps }) => <Input {...field} {...controlProps} />}
        />
      ),
    },
    {
      id: "dois",
      title: "Segunda",
      fields: ["second"],
      render: ({ goToStep, omitted }) => (
        <>
          <p>{`Não guardado: ${omitted.join(", ") || "nada"}`}</p>
          <FormField
            control={form.control}
            name="second"
            label="Segundo"
            render={({ field, controlProps }) => <Input {...field} {...controlProps} />}
          />
          <Button type="button" onClick={() => goToStep("um", { focus: "first" })}>
            Corrigir o primeiro
          </Button>
          <Button type="button" onClick={() => goToStep("nao-existe", { focus: "first" })}>
            Ir para nada
          </Button>
        </>
      ),
    },
  ];
  return (
    <StepForm
      form={form}
      steps={steps}
      mode={mode}
      formId="contexto"
      draftVersion={1}
      submitLabel="Salvar"
      pendingLabel="Salvando…"
      another={{ label: "Salvar e outro", announcement }}
      onCancel={vi.fn()}
      onSubmit={async (_values, context) => {
        if (context.another) form.reset({ first: "um", second: "" });
      }}
    />
  );
}

function renderHarness(props: Parameters<typeof Harness>[0]) {
  const user = aUser();
  const queryClient: QueryClient = createTestQueryClient();
  queryClient.setQueryData(accountKeys.me(), user);
  return renderInCompany(
    <NuqsTestingAdapter hasMemory>
      <Harness {...props} />
    </NuqsTestingAdapter>,
    { company: aCompany(), queryClient },
  );
}

beforeEach(() => {
  window.sessionStorage.clear();
});

const politeStatus = () =>
  screen.getAllByRole("status").find((element) => element.tagName === "P" && element.className.includes("sr-only"));

describe("StepForm render context: goToStep", () => {
  it("goes back to a step and focuses the named field, with the step's own focus not winning", async () => {
    renderHarness({ announcement: "Feito." });
    await screen.findByRole("heading", { level: 2, name: "Segunda" });
    await userEvent.click(screen.getByRole("button", { name: "Corrigir o primeiro" }));
    await screen.findByRole("heading", { level: 2, name: "Primeira" });
    await waitFor(() => expect(screen.getByRole("textbox", { name: "Primeiro" })).toHaveFocus());
  });

  it("ignores a step id that does not exist", async () => {
    renderHarness({ announcement: "Feito." });
    await screen.findByRole("heading", { level: 2, name: "Segunda" });
    await userEvent.click(screen.getByRole("button", { name: "Ir para nada" }));
    expect(screen.getByRole("heading", { level: 2, name: "Segunda" })).toBeInTheDocument();
  });

  it("only focuses the field in the page mode, scoped to its own form", async () => {
    renderHarness({ mode: "page", announcement: "Feito." });
    await screen.findByRole("heading", { level: 2, name: "Segunda" });
    await userEvent.click(screen.getByRole("button", { name: "Corrigir o primeiro" }));
    expect(screen.getByRole("textbox", { name: "Primeiro" })).toHaveFocus();
  });
});

describe("StepForm render context: omitted", () => {
  async function restoreWithoutTheFirst() {
    window.sessionStorage.setItem(
      draftKey(aUser().id, aCompany().id, "contexto"),
      JSON.stringify({
        version: 1,
        savedAt: new Date().toISOString(),
        step: "dois",
        furthest: "dois",
        values: { second: "dois" },
        omitted: ["first"],
      }),
    );
    renderHarness({ announcement: "Feito." });
    expect(await screen.findByText("Não guardado: first")).toBeInTheDocument();
  }

  it("names the sensitive fields the restored draft left out, until the person starts again", async () => {
    await restoreWithoutTheFirst();
    await userEvent.click(screen.getByRole("button", { name: "Começar de novo" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Começar de novo?" });
    await userEvent.click(within(dialog).getByRole("button", { name: "Começar de novo" }));
    expect(await screen.findByText("Não guardado: nada")).toBeInTheDocument();
  });

  it("names none of them in the next record", async () => {
    await restoreWithoutTheFirst();
    await userEvent.click(screen.getAllByRole("button", { name: "Salvar e outro" })[0]);
    expect(await screen.findByText("Não guardado: nada")).toBeInTheDocument();
  });

  it("is empty on the edit page", async () => {
    renderHarness({ mode: "page", announcement: "Feito." });
    expect(await screen.findByText("Não guardado: nada")).toBeInTheDocument();
  });
});

describe("StepForm another.announcement as a function", () => {
  it("calls the function when the form is cleared, so the text can depend on what the save returned", async () => {
    let text = "Antes.";
    renderHarness({ announcement: () => text });
    await screen.findByRole("heading", { level: 2, name: "Segunda" });
    text = "Pagamento registrado. Formulário limpo.";
    await userEvent.type(screen.getByRole("textbox", { name: "Segundo" }), "dois");
    await userEvent.click(screen.getAllByRole("button", { name: "Salvar e outro" })[0]);
    await waitFor(() => expect(politeStatus()).toHaveTextContent(/^Pagamento registrado\. Formulário limpo\. Etapa 2 de 2/));
  });

  it("still takes a plain string", async () => {
    renderHarness({ announcement: "Feito. Formulário limpo." });
    await screen.findByRole("heading", { level: 2, name: "Segunda" });
    await userEvent.type(screen.getByRole("textbox", { name: "Segundo" }), "dois");
    await userEvent.click(screen.getAllByRole("button", { name: "Salvar e outro" })[0]);
    await waitFor(() => expect(politeStatus()).toHaveTextContent(/^Feito\. Formulário limpo\. Etapa 2 de 2/));
  });
});
