import { zodResolver } from "@hookform/resolvers/zod";
import { QueryClient } from "@tanstack/react-query";
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { NuqsTestingAdapter, type OnUrlUpdateFunction } from "nuqs/adapters/testing";
import { useForm } from "react-hook-form";
import { describe, expect, it, vi } from "vitest";
import { z } from "zod";

import { Input } from "@/components/ui/input";
import { accountKeys } from "@/lib/account/keys";
import { ApiError } from "@/lib/api/api-error";
import { draftKey } from "@/lib/drafts";
import { formatDateTimeText } from "@/lib/formatters";
import { aCompany, aUser } from "@/test/factories";
import { createTestQueryClient, renderInCompany } from "@/test/render";

import { FormField } from "./form-field";
import { LabeledValue } from "./labeled-value";
import { StepForm, type StepDefinition, type StepSubmitContext } from "./step-form";

const schema = z
  .object({
    name: z.string().trim().min(1, { error: "Informe o nome." }),
    document: z.string().trim().min(1, { error: "Informe um CPF ou CNPJ." }),
    later: z.boolean(),
    amount: z.string().trim(),
    notes: z.string(),
  })
  .superRefine((values, context) => {
    if (!values.later && values.amount === "") {
      context.addIssue({ code: "custom", path: ["amount"], message: "Informe o valor." });
    }
  });

type Values = z.input<typeof schema>;

const DEFAULTS: Values = { name: "", document: "", later: false, amount: "", notes: "" };
const USER = aUser();
const COMPANY = aCompany();
const KEY = draftKey(USER.id, COMPANY.id, "parceiro-teste");

type HarnessProps = {
  onSave?: (values: Values, context: StepSubmitContext) => unknown;
  onCancel?: () => void;
  mode?: "steps" | "page";
  hasPreset?: boolean;
  withAnother?: boolean;
  apiErrors?: { codes: Record<string, "alert"> };
};

function Harness({
  onSave = vi.fn(),
  onCancel = vi.fn(),
  mode = "steps",
  hasPreset = false,
  withAnother = false,
  apiErrors,
}: HarnessProps) {
  const form = useForm<Values>({
    resolver: zodResolver(schema),
    mode: "onTouched",
    defaultValues: DEFAULTS,
    shouldUnregister: false,
  });
  const steps: StepDefinition<Values>[] = [
    {
      id: "parceiro",
      title: "O parceiro",
      fields: ["name", "document", "later"],
      sensitive: [{ name: "document", label: "CPF ou CNPJ" }],
      render: () => (
        <>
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
          <label className="flex items-center gap-2">
            <input type="checkbox" {...form.register("later")} />
            Definir depois
          </label>
        </>
      ),
      review: (values) => (
        <>
          <LabeledValue label="Nome" value={values.name} />
          <LabeledValue label="Documento" value={values.document} />
        </>
      ),
    },
    {
      id: "valor",
      title: "O valor",
      fields: ["amount"],
      appliesWhen: (values) => !values.later,
      render: () => (
        <FormField
          control={form.control}
          name="amount"
          label="Valor"
          render={({ field, controlProps }) => <Input {...field} {...controlProps} />}
        />
      ),
      review: (values) => <LabeledValue label="Valor" value={values.amount} />,
    },
    {
      id: "notas",
      title: "Observações",
      optional: true,
      fields: ["notes"],
      render: () => (
        <FormField
          control={form.control}
          name="notes"
          label="Observações"
          optional
          render={({ field, controlProps }) => <Input {...field} {...controlProps} />}
        />
      ),
      review: (values) => <LabeledValue label="Observações" value={values.notes} />,
    },
  ];
  return (
    <StepForm
      form={form}
      steps={steps}
      mode={mode}
      formId="parceiro-teste"
      draftVersion={1}
      submitLabel={mode === "page" ? "Salvar" : "Cadastrar parceiro"}
      pendingLabel="Cadastrando…"
      review={{ consequence: (values) => `Ao cadastrar, ${values.name} entra na lista.` }}
      hasPreset={hasPreset}
      apiErrors={apiErrors}
      another={
        withAnother
          ? { label: "Salvar e cadastrar outro", announcement: "Parceiro cadastrado. Formulário limpo." }
          : undefined
      }
      onCancel={onCancel}
      onSubmit={async (values, context) => {
        await onSave(values, context);
        if (context.another) form.reset(DEFAULTS);
      }}
    />
  );
}

function renderSteps(
  props: HarnessProps = {},
  { searchParams = "", onUrlUpdate }: { searchParams?: string; onUrlUpdate?: OnUrlUpdateFunction } = {},
) {
  const queryClient: QueryClient = createTestQueryClient();
  queryClient.setQueryData(accountKeys.me(), USER);
  return renderInCompany(
    <NuqsTestingAdapter searchParams={searchParams} onUrlUpdate={onUrlUpdate} hasMemory>
      <Harness {...props} />
    </NuqsTestingAdapter>,
    { company: COMPANY, queryClient },
  );
}

const heading = (name: string) => screen.findByRole("heading", { level: 2, name });
const textbox = (name: string | RegExp) => screen.getByRole("textbox", { name });
const button = (name: string | RegExp) => screen.getByRole("button", { name });
const politeStatus = () =>
  screen.getAllByRole("status").find((element) => element.tagName === "P" && element.className.includes("sr-only"));

async function fillFirstStep() {
  await userEvent.type(textbox("Nome"), "Pedro");
  await userEvent.type(textbox("CPF ou CNPJ"), "52998224725");
}

async function reachReview() {
  await fillFirstStep();
  await userEvent.click(button("Continuar"));
  await heading("O valor");
  await userEvent.type(textbox("Valor"), "100");
  await userEvent.click(button("Continuar"));
  await heading("Observações (opcional)");
  await userEvent.click(button("Continuar"));
  await heading("Conferir");
}

function storedDraft(overrides: Record<string, unknown> = {}) {
  return {
    version: 1,
    savedAt: new Date().toISOString(),
    step: "valor",
    furthest: "valor",
    values: { name: "Pedro", later: false, amount: "250", notes: "" },
    omitted: ["document"],
    ...overrides,
  };
}

describe("StepForm, moving between steps", () => {
  it("opens on the first step with the progress in words and the list, focusing the first field", async () => {
    renderSteps();

    await heading("O parceiro");
    expect(screen.getByText("Etapa 1 de 4")).toBeInTheDocument();
    const nav = screen.getByRole("navigation", { name: "Etapas" });
    const items = within(nav).getAllByRole("listitem");
    expect(items).toHaveLength(4);
    expect(items[0]).toHaveTextContent("O parceiro, etapa 1 de 4, atual");
    expect(items[3]).toHaveTextContent("Conferir, etapa 4 de 4, ainda não preenchida");
    expect(within(nav).queryByRole("button")).not.toBeInTheDocument();
    expect(button("Continuar")).toHaveAttribute("type", "submit");
    expect(button("Cancelar")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Voltar" })).not.toBeInTheDocument();
    await waitFor(() => expect(textbox("Nome")).toHaveFocus());
    expect(textbox("Nome")).toHaveAttribute("enterkeyhint", "next");
  });

  it("checks only this step on Continuar, says how many fields to fix, and focuses the first", async () => {
    renderSteps();
    await heading("O parceiro");

    await userEvent.type(textbox("Nome"), "{Enter}");

    await waitFor(() => expect(textbox("Nome")).toHaveAccessibleDescription("Informe o nome."));
    expect(textbox("CPF ou CNPJ")).toHaveAccessibleDescription("Informe um CPF ou CNPJ.");
    expect(politeStatus()).toHaveTextContent("Corrija 2 campos para continuar.");
    expect(textbox("Nome")).toHaveFocus();
    expect(screen.getByRole("heading", { level: 2 })).toHaveTextContent("O parceiro");
  });

  it("moves forward, pushes the step to the URL, and goes back without checking or losing anything", async () => {
    const onUrlUpdate = vi.fn<OnUrlUpdateFunction>();
    renderSteps({}, { onUrlUpdate });
    await heading("O parceiro");

    await fillFirstStep();
    await userEvent.click(button("Continuar"));

    await heading("O valor");
    expect(screen.getByText("Etapa 2 de 4")).toBeInTheDocument();
    expect(politeStatus()).toHaveTextContent("Etapa 2 de 4: O valor");
    await waitFor(() => expect(textbox("Valor")).toHaveFocus());
    await waitFor(() => expect(onUrlUpdate).toHaveBeenCalled());
    expect(onUrlUpdate.mock.lastCall?.[0].queryString).toBe("?etapa=2");
    expect(onUrlUpdate.mock.lastCall?.[0].options.history).toBe("push");

    const nav = screen.getByRole("navigation", { name: "Etapas" });
    expect(within(nav).getByRole("button", { name: "O parceiro, etapa 1 de 4, concluída" })).toBeInTheDocument();
    expect(within(nav).getByText("O valor").closest("[aria-current]")).toHaveAttribute("aria-current", "step");

    await userEvent.click(button("Voltar"));

    await heading("O parceiro");
    expect(textbox("Nome")).toHaveValue("Pedro");
    expect(textbox("CPF ou CNPJ")).toHaveValue("52998224725");
  });

  it("goes back to a done step from the list", async () => {
    renderSteps();
    await heading("O parceiro");
    await fillFirstStep();
    await userEvent.click(button("Continuar"));
    await heading("O valor");

    await userEvent.click(button("O parceiro, etapa 1 de 4, concluída"));

    await heading("O parceiro");
  });

  it("drops a step that no longer applies and says the new count", async () => {
    renderSteps();
    await heading("O parceiro");

    await userEvent.click(screen.getByRole("checkbox", { name: "Definir depois" }));

    expect(await screen.findByText("Etapa 1 de 3")).toBeInTheDocument();
    expect(politeStatus()).toHaveTextContent("Agora são 3 etapas.");
  });

  it("names an optional step and says it can be left empty", async () => {
    renderSteps();
    await heading("O parceiro");
    await fillFirstStep();
    await userEvent.click(button("Continuar"));
    await heading("O valor");
    await userEvent.type(textbox("Valor"), "100");
    await userEvent.click(button("Continuar"));

    await heading("Observações (opcional)");
    expect(screen.getByText("Estes dados são opcionais. Continue se não tiver agora.")).toBeInTheDocument();
  });
});

describe("StepForm, the review and saving", () => {
  it("reviews every step with its consequence, edits one, and returns to the review", async () => {
    renderSteps();
    await heading("O parceiro");
    await reachReview();

    expect(screen.getByText("Confira os dados. Ainda não foi salvo nada.")).toBeInTheDocument();
    expect(screen.getAllByRole("heading", { level: 3 }).map((item) => item.textContent)).toEqual([
      "O parceiro",
      "O valor",
      "Observações (opcional)",
    ]);
    expect(screen.getByText("Ao cadastrar, Pedro entra na lista.")).toBeInTheDocument();
    expect(button("Cadastrar parceiro")).toHaveAttribute("type", "submit");

    await userEvent.click(button("Editar etapa O parceiro"));

    await heading("O parceiro");
    expect(screen.queryByRole("button", { name: "Voltar" })).not.toBeInTheDocument();
    await userEvent.clear(textbox("Nome"));
    await userEvent.type(textbox("Nome"), "Paulo");
    await userEvent.click(button("Voltar à conferência"));

    await heading("Conferir");
    expect(screen.getByText("Ao cadastrar, Paulo entra na lista.")).toBeInTheDocument();
  });

  it("saves with the saving verb and clears the draft", async () => {
    const onSave = vi.fn();
    renderSteps({ onSave });
    await heading("O parceiro");
    await reachReview();
    await userEvent.click(button("Cadastrar parceiro"));

    await waitFor(() => expect(onSave).toHaveBeenCalledTimes(1));
    expect(onSave).toHaveBeenCalledWith(
      { name: "Pedro", document: "52998224725", later: false, amount: "100", notes: "" },
      { another: false },
    );
    expect(window.sessionStorage.getItem(KEY)).toBeNull();
  });

  it("takes the person back to the step of a field the API refused", async () => {
    const onSave = vi.fn().mockRejectedValue(
      new ApiError({ status: 422, code: "invalid", message: "CPF inválido. Confira os números.", field: "document" }),
    );
    renderSteps({ onSave });
    await heading("O parceiro");
    await reachReview();

    await userEvent.click(button("Cadastrar parceiro"));

    await heading("O parceiro");
    await waitFor(() => expect(textbox("CPF ou CNPJ")).toHaveFocus());
    expect(textbox("CPF ou CNPJ")).toHaveAccessibleDescription("CPF inválido. Confira os números.");
    expect(politeStatus()).toHaveTextContent("Voltamos para a etapa 1, O parceiro: corrija o campo marcado.");
    expect(textbox("Nome")).toHaveValue("Pedro");
  });

  it("shows an error with no field at the top of the step, keeping what was typed", async () => {
    const onSave = vi.fn().mockRejectedValue(
      new ApiError({ status: 409, code: "conflict", message: "Já existe um parceiro com este documento." }),
    );
    renderSteps({ onSave, apiErrors: { codes: { conflict: "alert" } } });
    await heading("O parceiro");
    await reachReview();

    await userEvent.click(button("Cadastrar parceiro"));

    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent("Já existe um parceiro com este documento.");
    await waitFor(() => expect(alert).toHaveFocus());
    expect(screen.getByRole("heading", { level: 2 })).toHaveTextContent("Conferir");
  });

  it("saves and opens again for the next record when asked to add another", async () => {
    const onSave = vi.fn();
    renderSteps({ onSave, withAnother: true });
    await heading("O parceiro");
    await reachReview();

    const another = screen.getAllByRole("button", { name: "Salvar e cadastrar outro" });
    expect(another).toHaveLength(2);
    await userEvent.click(another[0]);

    await waitFor(() => expect(onSave).toHaveBeenCalledWith(expect.anything(), { another: true }));
    await heading("O parceiro");
    expect(textbox("Nome")).toHaveValue("");
    await waitFor(() =>
      expect(politeStatus()).toHaveTextContent("Parceiro cadastrado. Formulário limpo. Etapa 1 de 4."),
    );
    expect(textbox("Nome")).not.toHaveAccessibleDescription("Informe o nome.");
  });
});

describe("StepForm, the draft", () => {
  it("keeps what was typed in this tab when the page goes away, never the sensitive fields", async () => {
    renderSteps();
    await heading("O parceiro");
    await fillFirstStep();

    window.dispatchEvent(new Event("pagehide"));

    const raw = window.sessionStorage.getItem(KEY);
    expect(raw).not.toBeNull();
    expect(raw).not.toContain("52998224725");
    expect(JSON.parse(raw ?? "{}")).toMatchObject({
      version: 1,
      step: "parceiro",
      values: { name: "Pedro", later: false, amount: "", notes: "" },
      omitted: ["document"],
    });
    expect(window.localStorage.getItem(KEY)).toBeNull();
  });

  it("keeps the draft when the person leaves by a link before it was written", async () => {
    const { unmount } = renderSteps();
    await heading("O parceiro");
    await userEvent.type(textbox("Nome"), "Pedro");

    unmount();

    expect(JSON.parse(window.sessionStorage.getItem(KEY) ?? "{}")).toMatchObject({ values: { name: "Pedro" } });
  });

  it("writes the draft a second after a change", async () => {
    renderSteps();
    await heading("O parceiro");

    await userEvent.type(textbox("Nome"), "Pedro");

    await waitFor(() => expect(window.sessionStorage.getItem(KEY)).not.toBeNull(), { timeout: 2_500 });
  });

  it("restores the draft on its step, tells what it did not keep, and lets the person start again", async () => {
    const draft = storedDraft();
    window.sessionStorage.setItem(KEY, JSON.stringify(draft));
    renderSteps();

    await heading("O valor");
    expect(textbox("Valor")).toHaveValue("250");
    expect(screen.getByText("Recuperamos o que você digitou.")).toBeInTheDocument();
    expect(screen.getByText(`Guardado em ${formatDateTimeText(draft.savedAt)}.`)).toBeInTheDocument();
    expect(screen.getByText("Por segurança, não guardamos: CPF ou CNPJ. Preencha de novo.")).toBeInTheDocument();
    expect(politeStatus()).toHaveTextContent("Recuperamos o que você digitou. Etapa 2 de 4: O valor.");
    expect(textbox("Valor")).not.toHaveAccessibleDescription("Informe o valor.");

    await userEvent.click(button("Começar de novo"));
    const dialog = await screen.findByRole("alertdialog", { name: "Começar de novo?" });
    expect(dialog).toHaveTextContent("O que foi recuperado será perdido e o cadastro volta ao início.");
    await userEvent.click(within(dialog).getByRole("button", { name: "Começar de novo" }));

    await heading("O parceiro");
    expect(textbox("Nome")).toHaveValue("");
    expect(screen.queryByText("Recuperamos o que você digitou.")).not.toBeInTheDocument();
    expect(window.sessionStorage.getItem(KEY)).toBeNull();
  });

  it("asks again for a field it did not keep before saving", async () => {
    window.sessionStorage.setItem(KEY, JSON.stringify(storedDraft({ step: "notas", furthest: "notas" })));
    renderSteps();
    await heading("Observações (opcional)");

    await userEvent.click(button("Continuar"));

    await heading("O parceiro");
    expect(politeStatus()).toHaveTextContent("Voltamos para a etapa 1, O parceiro: corrija o campo marcado.");
    await waitFor(() => expect(textbox("CPF ou CNPJ")).toHaveFocus());
  });

  it("hides the notice when the step changes", async () => {
    window.sessionStorage.setItem(KEY, JSON.stringify(storedDraft()));
    renderSteps();
    await heading("O valor");

    await userEvent.click(button("Voltar"));

    await heading("O parceiro");
    expect(screen.queryByText("Recuperamos o que você digitou.")).not.toBeInTheDocument();
  });

  it("applies no draft when the link brings its own answers", async () => {
    window.sessionStorage.setItem(KEY, JSON.stringify(storedDraft()));
    renderSteps({ hasPreset: true });

    await heading("O parceiro");
    expect(textbox("Nome")).toHaveValue("");
    expect(screen.queryByText("Recuperamos o que você digitou.")).not.toBeInTheDocument();
  });

  it("applies no draft of another version or older than 8 hours", async () => {
    window.sessionStorage.setItem(
      KEY,
      JSON.stringify(storedDraft({ savedAt: new Date(Date.now() - 8 * 60 * 60 * 1000 - 1_000).toISOString() })),
    );
    const { unmount } = renderSteps();
    await heading("O parceiro");
    expect(window.sessionStorage.getItem(KEY)).toBeNull();
    unmount();

    window.sessionStorage.setItem(KEY, JSON.stringify(storedDraft({ version: 2 })));
    renderSteps();
    await heading("O parceiro");
    expect(window.sessionStorage.getItem(KEY)).toBeNull();
  });
});

describe("StepForm, leaving", () => {
  it("leaves at once when nothing was typed", async () => {
    const onCancel = vi.fn();
    renderSteps({ onCancel });
    await heading("O parceiro");

    await userEvent.click(button("Cancelar"));

    expect(onCancel).toHaveBeenCalledTimes(1);
  });

  it("asks before discarding what was typed, then clears the draft", async () => {
    const onCancel = vi.fn();
    renderSteps({ onCancel });
    await heading("O parceiro");
    await userEvent.type(textbox("Nome"), "Pedro");
    window.dispatchEvent(new Event("pagehide"));
    expect(window.sessionStorage.getItem(KEY)).not.toBeNull();

    await userEvent.click(button("Cancelar"));
    const dialog = await screen.findByRole("alertdialog", { name: "Descartar as alterações?" });
    await userEvent.click(within(dialog).getByRole("button", { name: "Descartar" }));

    await waitFor(() => expect(onCancel).toHaveBeenCalledTimes(1));
    expect(window.sessionStorage.getItem(KEY)).toBeNull();
  });
});

describe("StepForm as the edit page", () => {
  it("shows every step as a section of one page, with Cancelar and Salvar", async () => {
    const onSave = vi.fn();
    renderSteps({ mode: "page", onSave });

    expect(screen.getAllByRole("heading", { level: 2 }).map((item) => item.textContent)).toEqual([
      "O parceiro",
      "O valor",
      "Observações (opcional)",
    ]);
    expect(screen.queryByText(/Etapa/)).not.toBeInTheDocument();
    expect(button("Cancelar")).toBeInTheDocument();

    await userEvent.type(textbox("Nome"), "Pedro");
    await userEvent.type(textbox("CPF ou CNPJ"), "52998224725");
    await userEvent.type(textbox("Valor"), "100");
    await userEvent.click(button("Salvar"));

    await waitFor(() => expect(onSave).toHaveBeenCalledWith(expect.objectContaining({ name: "Pedro" }), { another: false }));
    expect(window.sessionStorage.length).toBe(0);
  });
});
