import { zodResolver } from "@hookform/resolvers/zod";
import { QueryClientProvider } from "@tanstack/react-query";
import { configure, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { NuqsTestingAdapter, type OnUrlUpdateFunction } from "nuqs/adapters/testing";
import { useEffect, type ReactNode } from "react";
import { useForm } from "react-hook-form";
import { vi } from "vitest";
import { z } from "zod";

import { FormField } from "@/components/shared/form-field";
import { LabeledValue } from "@/components/shared/labeled-value";
import {
  StepForm,
  type StepDefinition,
  type StepFormProps,
  type StepSubmitContext,
} from "@/components/shared/step-form";
import { Input } from "@/components/ui/input";
import { TooltipProvider } from "@/components/ui/tooltip";
import { ActiveCompanyProvider } from "@/lib/account/active-company-context";
import { accountKeys } from "@/lib/account/keys";
import type { components } from "@/lib/api/schema";
import { draftKey } from "@/lib/drafts";

import { aCompany, aUser } from "./factories";
import { createTestQueryClient } from "./render";

type CompanyData = components["schemas"]["CompanyData"];

const schema = z
  .object({
    name: z.string().trim().min(1, { error: "Informe o nome." }),
    document: z.string().trim().min(1, { error: "Informe um CPF ou CNPJ." }),
    later: z.boolean(),
    pix_key: z.string(),
    bank: z.object({ branch: z.string(), number: z.string() }),
    code: z.string(),
    attachment: z.custom<File | null>(() => true),
    amount: z.string().trim(),
    notes: z.string(),
  })
  .superRefine((values, context) => {
    if (!values.later && values.amount === "") {
      context.addIssue({ code: "custom", path: ["amount"], message: "Informe o valor." });
    }
  });

export type HarnessValues = z.input<typeof schema>;

export const HARNESS_DEFAULTS: HarnessValues = {
  name: "",
  document: "",
  later: false,
  pix_key: "",
  bank: { branch: "", number: "" },
  code: "",
  attachment: null,
  amount: "",
  notes: "",
};

export const HARNESS_USER = aUser();
export const HARNESS_COMPANY = aCompany();
export const HARNESS_OTHER_COMPANY = aCompany({
  id: "01960000-0000-7000-8000-0000000000c2",
  name: "Fazenda Santa Luzia",
});
export const HARNESS_FORM_ID = "parceiro-teste";
export const HARNESS_VERSION = 1;

export function harnessKey(
  company: CompanyData = HARNESS_COMPANY,
  formId: string = HARNESS_FORM_ID,
): string {
  return draftKey(HARNESS_USER.id, company.id, formId);
}

export type HarnessProps = {
  onSave?: (values: HarnessValues, context: StepSubmitContext) => unknown;
  onCancel?: () => void;
  mode?: "steps" | "page";
  hasPreset?: boolean;
  withAnother?: boolean;
  withReview?: boolean;
  apiErrors?: StepFormProps<HarnessValues, unknown, HarnessValues>["apiErrors"];
  defaults?: Partial<HarnessValues>;
  errorSummary?: boolean;
  filledNotes?: string;
};

function textField(
  form: ReturnType<typeof useForm<HarnessValues>>,
  name: "name" | "document" | "pix_key" | "bank.branch" | "bank.number" | "code" | "amount" | "notes",
  label: string,
  optional = false,
): ReactNode {
  return (
    <FormField
      control={form.control}
      name={name}
      label={label}
      optional={optional}
      render={({ field, controlProps }) => <Input {...field} {...controlProps} />}
    />
  );
}

export function StepFormHarness({
  onSave = vi.fn(),
  onCancel = vi.fn(),
  mode = "steps",
  hasPreset = false,
  withAnother = false,
  withReview = true,
  apiErrors,
  defaults,
  errorSummary,
  filledNotes,
}: HarnessProps) {
  const form = useForm<HarnessValues>({
    resolver: zodResolver(schema),
    mode: "onTouched",
    defaultValues: { ...HARNESS_DEFAULTS, ...defaults },
    shouldUnregister: false,
  });
  useEffect(() => {
    if (filledNotes !== undefined) form.setValue("notes", filledNotes);
  }, [filledNotes, form]);
  const steps: StepDefinition<HarnessValues>[] = [
    {
      id: "parceiro",
      title: "O parceiro",
      fields: ["name", "document", "later"],
      sensitive: [{ name: "document", label: "CPF ou CNPJ" }],
      render: () => (
        <>
          {textField(form, "name", "Nome")}
          {textField(form, "document", "CPF ou CNPJ")}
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
      id: "conta",
      title: "A conta",
      fields: ["pix_key", "bank.branch", "bank.number", "code", "attachment"],
      sensitive: [
        { name: "pix_key", label: "Chave PIX" },
        { name: "bank.branch", label: "Agência" },
        { name: "bank.number", label: "Número da conta" },
        { name: "code", label: "Código" },
        { name: "attachment", label: "Arquivo", file: true },
      ],
      render: () => (
        <>
          {textField(form, "pix_key", "Chave PIX")}
          {textField(form, "bank.branch", "Agência")}
          {textField(form, "bank.number", "Número da conta")}
          {textField(form, "code", "Código")}
          <label className="flex flex-col gap-1">
            Arquivo
            <input
              type="file"
              onChange={(event) =>
                form.setValue("attachment", event.target.files?.[0] ?? null, {
                  shouldDirty: true,
                })
              }
            />
          </label>
        </>
      ),
      review: (values) => <LabeledValue label="Chave PIX" value={values.pix_key} />,
    },
    {
      id: "valor",
      title: "O valor",
      fields: ["amount"],
      appliesWhen: (values) => !values.later,
      render: () => textField(form, "amount", "Valor"),
      review: (values) => <LabeledValue label="Valor" value={values.amount} />,
    },
    {
      id: "notas",
      title: "Observações",
      optional: true,
      fields: ["notes"],
      render: () => textField(form, "notes", "Observações", true),
      review: (values) => <LabeledValue label="Observações" value={values.notes} />,
    },
  ];
  return (
    <StepForm
      form={form}
      steps={steps}
      mode={mode}
      formId={HARNESS_FORM_ID}
      draftVersion={HARNESS_VERSION}
      submitLabel={mode === "page" ? "Salvar" : "Cadastrar parceiro"}
      pendingLabel="Cadastrando…"
      review={
        withReview
          ? { consequence: (values) => `Ao cadastrar, ${values.name} entra na lista.` }
          : undefined
      }
      hasPreset={hasPreset}
      filledByForm={filledNotes === undefined ? undefined : ["notes"]}
      apiErrors={apiErrors}
      errorSummary={errorSummary}
      another={
        withAnother
          ? {
              label: "Salvar e cadastrar outro",
              announcement: "Parceiro cadastrado. Formulário limpo.",
            }
          : undefined
      }
      onCancel={onCancel}
      onSubmit={async (values, context) => {
        await onSave(values, context);
        if (context.another) form.reset(HARNESS_DEFAULTS);
      }}
    />
  );
}

type RenderOptions = {
  searchParams?: string;
  onUrlUpdate?: OnUrlUpdateFunction;
  company?: CompanyData;
  page?: () => ReactNode;
};

export function renderStepForm(props: HarnessProps = {}, options: RenderOptions = {}) {
  const queryClient = createTestQueryClient();
  queryClient.setQueryData(accountKeys.me(), HARNESS_USER);
  const active = {
    company: options.company ?? HARNESS_COMPANY,
    search: options.searchParams ?? "",
  };
  const membership = {
    member_id: "01960000-0000-7000-8000-0000000000a1",
    role: "owner" as const,
    permissions: [],
  };

  function Providers({ children }: { children: ReactNode }) {
    return (
      <QueryClientProvider client={queryClient}>
        <TooltipProvider>
          <ActiveCompanyProvider value={{ company: active.company, membership }}>
            <NuqsTestingAdapter
              searchParams={active.search}
              onUrlUpdate={options.onUrlUpdate}
              hasMemory
            >
              {children}
            </NuqsTestingAdapter>
          </ActiveCompanyProvider>
        </TooltipProvider>
      </QueryClientProvider>
    );
  }

  const page = options.page ?? (() => <StepFormHarness {...props} />);
  const view = render(page(), { wrapper: Providers });
  return {
    ...view,
    queryClient,
    switchCompany: (company: CompanyData) => {
      active.company = company;
      view.rerender(page());
    },
    browserTo: (search: string) => {
      active.search = search;
      view.rerender(page());
    },
  };
}

export function relaxTimeouts(): void {
  configure({ asyncUtilTimeout: 5_000 });
  vi.setConfig({ testTimeout: 30_000 });
}

export const HARNESS_FILLED: Partial<HarnessValues> = {
  name: "Pedro",
  document: "52998224725",
  amount: "100",
};

export async function dirtyAtReview(): Promise<void> {
  const heading = (name: string) => screen.findByRole("heading", { level: 2, name });
  await heading("Conferir");
  await userEvent.click(screen.getByRole("button", { name: "Editar etapa O parceiro" }));
  await heading("O parceiro");
  await userEvent.type(screen.getByRole("textbox", { name: "Nome" }), " Silva");
  await userEvent.click(screen.getByRole("button", { name: "Voltar à conferência" }));
  await heading("Conferir");
}

export async function typeThroughToReview(): Promise<void> {
  const heading = (name: string) => screen.findByRole("heading", { level: 2, name });
  const textbox = (name: string) => screen.getByRole("textbox", { name });
  const next = () => userEvent.click(screen.getByRole("button", { name: "Continuar" }));
  await heading("O parceiro");
  await userEvent.type(textbox("Nome"), "Pedro");
  await userEvent.type(textbox("CPF ou CNPJ"), "52998224725");
  await next();
  await heading("A conta");
  await next();
  await heading("O valor");
  await userEvent.type(textbox("Valor"), "100");
  await next();
  await heading("Observações (opcional)");
  await next();
  await heading("Conferir");
}

export function storedHarnessDraft(overrides: Record<string, unknown> = {}) {
  return {
    version: HARNESS_VERSION,
    savedAt: new Date().toISOString(),
    step: "valor",
    furthest: "valor",
    values: { name: "Pedro", later: false, amount: "250", notes: "" },
    omitted: ["document"],
    ...overrides,
  };
}
