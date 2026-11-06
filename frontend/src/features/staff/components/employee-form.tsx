"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { Info } from "lucide-react";
import { useRouter } from "next/navigation";
import { useRef, useState } from "react";
import { useForm, useWatch, type ControllerRenderProps, type FieldValues, type Resolver } from "react-hook-form";

import { DateInput } from "@/components/shared/date-input";
import { DocumentInput } from "@/components/shared/document-input";
import { DocumentTitle } from "@/components/shared/document-title";
import { ErrorAlert } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { Form } from "@/components/shared/form";
import { FormActions } from "@/components/shared/form-actions";
import { FormField, type FieldControlProps } from "@/components/shared/form-field";
import { Phone } from "@/components/shared/formatted-values";
import { LabeledValue, LabeledValueList } from "@/components/shared/labeled-value";
import { NotFoundState } from "@/components/shared/not-found-state";
import { PageBreadcrumb } from "@/components/shared/page-breadcrumb";
import { PageHeader } from "@/components/shared/page-header";
import { PhoneInput } from "@/components/shared/phone-input";
import { StepForm, type StepDefinition } from "@/components/shared/step-form";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { FieldLegend, FieldSet } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { RadioGroup } from "@/components/ui/radio-group";
import { Skeleton } from "@/components/ui/skeleton";
import { Textarea } from "@/components/ui/textarea";
import { useCan } from "@/lib/account/active-company-context";
import { ApiError, errorMessage, isApiError } from "@/lib/api/api-error";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { formatDocument } from "@/lib/formatters";
import { normalizeDocument } from "@/lib/masks";
import { notify } from "@/lib/notify";
import { PARTNER_TYPE_LABELS, type Partner } from "@/lib/records/partners";
import { checkDocument } from "@/lib/validators";

import {
  employeeQueryOptions,
  findPartnerByDocument,
  useEmployee,
  useRegisterEmployee,
  useSavePartner,
  useUpdateEmployee,
  type Employee,
  type UpdateEmployeeBody,
} from "../api/employees";
import { staffKeys } from "../api/keys";
import {
  EMPLOYEES_PATH,
  KIND_LABELS,
  employeeHref,
  nameOf,
  startLabel,
} from "../lib/labels";
import { isForbidden, isNotFound } from "../lib/page-errors";
import { todayIn } from "../lib/time";
import {
  TEXT_MAX_LENGTH,
  employeeEditSchema,
  employeeSchema,
  textLength,
  type EmployeeEditInput,
  type EmployeeEditValues,
  type EmployeeInput,
  type EmployeeValues,
} from "../schemas/staff-schemas";
import { ProblemAlert, problemOf, type Problem } from "./dialog-parts";
import { RadioChoice } from "./radio-choice";
import { TextLink } from "@/components/shared/text-link";

const TRAIL = [{ label: "Funcionários", href: EMPLOYEES_PATH }] as const;
const TITLE = "Cadastrar funcionário";
const KIND_LINE = "O tipo não muda depois de salvo. Se um diarista for registrado, desligue-o e cadastre-o de novo como Registrado.";
const DAY_LABORER_LINE = "Ele continua ativo nos dias em que não vem. Desligue só quando ele não voltar.";
const DOCUMENT_IN_USE =
  "Já existe um parceiro com este CPF nesta companhia. Confira o CPF; se estiver certo, peça a quem tem acesso a Parceiros para marcá-lo como Funcionário.";
const PARTNER_PERMISSION = "O cadastro de parceiros pede outra permissão. Fale com um dono da companhia.";

const API_ERRORS: ApiErrorOptions<EmployeeInput> = {
  codes: {
    partner_document_in_use: "document",
    partner_not_employee: "alert",
    employee_exists: "alert",
    forbidden: "alert",
    not_found: "alert",
    conflict: "alert",
  },
};

const EMPTY: EmployeeInput = {
  document: "",
  name: "",
  phone: "",
  kind: "registered",
  job_title: "",
  admitted_on: "",
  notes: "",
};

function partnerSearchKey(document: string) {
  return [...staffKeys.all, "partner-by-document", document] as const;
}

function typesText(partner: Partner): string {
  return partner.types.map((type) => PARTNER_TYPE_LABELS[type]).join(", ");
}

function NotesControl({
  field,
  controlProps,
}: {
  field: Pick<ControllerRenderProps<FieldValues, string>, "value" | "onChange" | "onBlur" | "name" | "ref">;
  controlProps: FieldControlProps;
}) {
  return (
    <>
      <Textarea {...controlProps} {...field} rows={3} className="max-md:text-base" />
      <p aria-hidden="true" className="text-right text-sm text-muted-foreground tabular-nums">
        {`${textLength(String(field.value ?? ""))}/${TEXT_MAX_LENGTH}`}
      </p>
    </>
  );
}

function FoundNotice({ partner }: { partner: Partner }) {
  const canReadPartner = useCan("partner:read");
  if (partner.types.includes("employee")) {
    return (
      <Alert variant="info" role="status">
        <Info aria-hidden="true" />
        <AlertDescription>{`Este cadastro já é Funcionário: ${partner.name}. Falta só registrar o trabalho.`}</AlertDescription>
      </Alert>
    );
  }
  return (
    <Alert variant="info" role="status">
      <Info aria-hidden="true" />
      <AlertDescription className="flex flex-col items-start gap-2">
        <p>{`Já existe um cadastro com este CPF: ${partner.name} (${typesText(partner)}). Ele será marcado também como Funcionário. Para mudar o nome ou o celular, edite o parceiro.`}</p>
        {canReadPartner ? <TextLink href={`/parceiros/${partner.id}`}>Ver o cadastro</TextLink> : null}
      </AlertDescription>
    </Alert>
  );
}

function EmployeeCreate() {
  const router = useRouter();
  const queryClient = useQueryClient();
  const canReadPartner = useCan("partner:read");
  const savePartner = useSavePartner();
  const register = useRegisterEmployee();
  const saved = useRef<Partner | null>(null);
  const [failure, setFailure] = useState<{ code: string; partnerId: string } | null>(null);
  const resolver: Resolver<EmployeeInput, unknown, EmployeeValues> = (values, context, options) => {
    const found = queryClient.getQueryData<Partner | null>(partnerSearchKey(normalizeDocument(values.document))) != null;
    return zodResolver(employeeSchema({ dayLaborer: values.kind === "day_laborer", found }))(values, context, options);
  };
  const form = useForm<EmployeeInput, unknown, EmployeeValues>({
    resolver,
    mode: "onTouched",
    defaultValues: { ...EMPTY, admitted_on: todayIn() },
    shouldUnregister: false,
  });
  const document = useWatch({ control: form.control, name: "document" });
  const kind = useWatch({ control: form.control, name: "kind" });
  const name = useWatch({ control: form.control, name: "name" });
  const normalized = normalizeDocument(document);
  const searchable = canReadPartner && checkDocument(normalized) === "valid";
  const search = useQuery({
    queryKey: partnerSearchKey(normalized),
    queryFn: ({ signal }) => findPartnerByDocument(normalized, signal),
    enabled: searchable,
    staleTime: 30_000,
  });
  const partner = searchable ? (search.data ?? null) : null;
  const dayLaborer = kind === "day_laborer";

  const searchStatus = !searchable
    ? ""
    : search.isFetching
      ? "Procurando cadastro com este CPF…"
      : partner
        ? `Cadastro encontrado: ${partner.name}.`
        : search.isSuccess
          ? "Nenhum cadastro com este CPF."
          : "";

  const steps: StepDefinition<EmployeeInput>[] = [
    {
      id: "pessoa",
      title: "A pessoa",
      fields: ["document", "name", "phone"],
      sensitive: [{ name: "document", label: "CPF" }],
      render: () => (
        <div className="flex flex-col gap-4">
          <FormField
            control={form.control}
            name="document"
            label="CPF"
            render={({ field, controlProps }) => (
              <DocumentInput
                {...controlProps}
                value={field.value}
                onChange={field.onChange}
                onBlur={field.onBlur}
                ref={field.ref}
                name={field.name}
                placeholder="000.000.000-00"
              />
            )}
          />
          <p role="status" className="sr-only">
            {searchStatus}
          </p>
          {partner ? (
            <>
              <FoundNotice partner={partner} />
              <LabeledValueList>
                <LabeledValue label="Nome" value={partner.name} />
                <LabeledValue label="Celular" value={<Phone value={partner.phone} />} />
              </LabeledValueList>
            </>
          ) : (
            <div className="grid gap-4 md:grid-cols-2">
              <FormField
                control={form.control}
                name="name"
                label="Nome"
                render={({ field, controlProps }) => <Input {...controlProps} {...field} autoComplete="off" />}
              />
              <FormField
                control={form.control}
                name="phone"
                label="Celular (opcional)"
                description="O número do WhatsApp dele. Sem ele, não dá para dar acesso por mensagem."
                render={({ field, controlProps }) => (
                  <PhoneInput
                    {...controlProps}
                    value={field.value ?? ""}
                    onChange={field.onChange}
                    onBlur={field.onBlur}
                    ref={field.ref}
                    name={field.name}
                  />
                )}
              />
            </div>
          )}
        </div>
      ),
    },
    {
      id: "trabalho",
      title: "O trabalho",
      fields: ["kind", "job_title", "admitted_on", "notes"],
      render: () => (
        <div className="flex flex-col gap-4">
          {failure?.code === "employee_exists" ? (
            <TextLink href={`${EMPLOYEES_PATH}?parceiro=${failure.partnerId}&situacao=all`} className="self-start">
              Ver os funcionários
            </TextLink>
          ) : null}
          <FormField
            control={form.control}
            name="kind"
            label="Tipo"
            hideLabel
            render={({ field }) => (
              <FieldSet className="gap-2">
                <FieldLegend variant="label">Tipo</FieldLegend>
                <RadioGroup
                  ref={field.ref}
                  name={field.name}
                  value={field.value}
                  onValueChange={field.onChange}
                  className="grid gap-2 sm:grid-cols-2"
                >
                  <RadioChoice value="registered" label="Registrado" description="CLT." />
                  <RadioChoice value="day_laborer" label="Diarista" description="Paga por dia trabalhado." />
                </RadioGroup>
                <p className="text-sm text-muted-foreground">
                  {dayLaborer ? `${KIND_LINE} ${DAY_LABORER_LINE}` : KIND_LINE}
                </p>
              </FieldSet>
            )}
          />
          <div className="grid gap-4 md:grid-cols-2">
            <FormField
              control={form.control}
              name="job_title"
              label="Função"
              render={({ field, controlProps }) => (
                <Input
                  {...controlProps}
                  {...field}
                  autoComplete="off"
                  placeholder={dayLaborer ? "Colheita" : "Operador de secador"}
                />
              )}
            />
            <FormField
              control={form.control}
              name="admitted_on"
              label={startLabel(kind)}
              description={dayLaborer ? "O primeiro dia em que ele trabalhou." : undefined}
              render={({ field, controlProps }) => (
                <DateInput
                  {...controlProps}
                  value={field.value}
                  onChange={field.onChange}
                  onBlur={field.onBlur}
                  ref={field.ref}
                  name={field.name}
                />
              )}
            />
          </div>
          <FormField control={form.control} name="notes" label="Observações" optional render={NotesControl} />
          <Alert variant="info" role="status">
            <Info aria-hidden="true" />
            <AlertDescription>
              {`Ao cadastrar, ${partner?.name ?? (name.trim() || "a pessoa")} aparece em Funcionários como Ativo e entra no cadastro de parceiros como Funcionário.`}
            </AlertDescription>
          </Alert>
        </div>
      ),
    },
  ];

  const ensurePartner = async (values: EmployeeValues): Promise<Partner> => {
    if (saved.current && saved.current.document === values.document) return saved.current;
    const existing = canReadPartner
      ? await queryClient.fetchQuery({
          queryKey: partnerSearchKey(values.document),
          queryFn: ({ signal }) => findPartnerByDocument(values.document, signal),
          staleTime: 30_000,
        })
      : null;
    try {
      saved.current = await savePartner.mutateAsync({
        existing,
        document: values.document,
        name: values.name,
        phone: values.phone,
      });
    } catch (error) {
      if (!isApiError(error)) throw error;
      if (error.code === "partner_document_in_use") throw new ApiError({ ...error, message: DOCUMENT_IN_USE });
      if (error.status === 403) throw new ApiError({ ...error, message: `${error.message} ${PARTNER_PERMISSION}` });
      if (error.code === "not_found") void queryClient.invalidateQueries({ queryKey: partnerSearchKey(values.document) });
      throw error;
    }
    return saved.current;
  };

  const onSubmit = async (values: EmployeeValues) => {
    setFailure(null);
    const person = await ensurePartner(values);
    try {
      const employee = await register.mutateAsync({
        partner_id: person.id,
        kind: values.kind,
        job_title: values.job_title,
        admitted_on: values.admitted_on,
        notes: values.notes,
      });
      notify.success("Funcionário cadastrado.");
      router.push(employeeHref(employee.id));
    } catch (error) {
      if (!isApiError(error)) throw error;
      setFailure({ code: error.code, partnerId: person.id });
      if (error.code === "invalid" || error.status === 401) throw error;
      throw new ApiError({ ...error, message: `O cadastro de ${person.name} foi salvo, mas o funcionário não. ${error.message}` });
    }
  };

  return (
    <div className="mx-auto w-full max-w-2xl">
      <DocumentTitle title={TITLE} />
      <PageHeader title={TITLE} breadcrumb={<PageBreadcrumb trail={TRAIL} current={TITLE} />} />
      <StepForm
        form={form}
        steps={steps}
        mode="steps"
        formId="funcionario"
        draftVersion={1}
        submitLabel={TITLE}
        pendingLabel="Cadastrando…"
        apiErrors={API_ERRORS}
        onCancel={() => router.push(EMPLOYEES_PATH)}
        onSubmit={onSubmit}
      />
    </div>
  );
}

function editDefaults(employee: Employee): EmployeeEditInput {
  return { job_title: employee.job_title, admitted_on: employee.admitted_on, notes: employee.notes ?? "" };
}

function EmployeeEditForm({ employee }: { employee: Employee }) {
  const router = useRouter();
  const queryClient = useQueryClient();
  const update = useUpdateEmployee(employee.id);
  const [problem, setProblem] = useState<Problem | null>(null);
  const dayLaborer = employee.kind === "day_laborer";
  const form = useForm<EmployeeEditInput, unknown, EmployeeEditValues>({
    resolver: zodResolver(employeeEditSchema(dayLaborer)),
    mode: "onTouched",
    defaultValues: editDefaults(employee),
  });

  const onSubmit = async (values: EmployeeEditValues) => {
    setProblem(null);
    const body: UpdateEmployeeBody = {
      ...(values.job_title !== employee.job_title ? { job_title: values.job_title } : {}),
      ...(values.admitted_on !== employee.admitted_on ? { admitted_on: values.admitted_on } : {}),
      ...(values.notes !== employee.notes ? { notes: values.notes } : {}),
      version: employee.version,
    };
    try {
      await update.mutateAsync(body);
    } catch (error) {
      if (isApiError(error) && error.code === "conflict") setProblem(problemOf(error));
      throw error;
    }
    notify.success("Alterações salvas.");
    router.push(employeeHref(employee.id));
  };

  const refresh = async () => {
    const fresh = await queryClient.fetchQuery({ ...employeeQueryOptions(employee.id), staleTime: 0 });
    form.reset(editDefaults(fresh));
    setProblem(null);
  };

  return (
    <Form form={form} onSubmit={onSubmit} apiErrors={{ codes: { conflict: "none" } }} className="gap-8">
      {problem ? <ProblemAlert problem={problem} onRefresh={() => void refresh()} /> : null}
      <section aria-labelledby="pessoa" className="flex flex-col gap-4">
        <h2 id="pessoa" className="text-lg font-semibold">
          A pessoa
        </h2>
        <LabeledValueList>
          <LabeledValue label="Nome" value={nameOf(employee)} />
          <LabeledValue label="CPF" value={formatDocument(employee.partner_document)} />
        </LabeledValueList>
        <p className="text-sm text-muted-foreground">Nome e celular mudam no cadastro do parceiro.</p>
      </section>
      <section aria-labelledby="trabalho" className="flex flex-col gap-4">
        <h2 id="trabalho" className="text-lg font-semibold">
          O trabalho
        </h2>
        <LabeledValueList>
          <LabeledValue label="Tipo" value={KIND_LABELS[employee.kind]} />
        </LabeledValueList>
        <p className="text-sm text-muted-foreground">O tipo não muda depois de salvo.</p>
        <div className="grid gap-4 md:grid-cols-2">
          <FormField
            control={form.control}
            name="job_title"
            label="Função"
            render={({ field, controlProps }) => <Input {...controlProps} {...field} autoComplete="off" />}
          />
          <FormField
            control={form.control}
            name="admitted_on"
            label={startLabel(employee.kind)}
            render={({ field, controlProps }) => (
              <DateInput
                {...controlProps}
                value={field.value}
                onChange={field.onChange}
                onBlur={field.onBlur}
                ref={field.ref}
                name={field.name}
              />
            )}
          />
        </div>
        <FormField control={form.control} name="notes" label="Observações" optional render={NotesControl} />
      </section>
      <FormActions submitLabel="Salvar" pendingLabel="Salvando…" onCancel={() => router.push(employeeHref(employee.id))} />
    </Form>
  );
}

function EmployeeEdit({ id }: { id: string }) {
  const employee = useEmployee(id);
  if (isForbidden(employee.error)) return <ForbiddenState />;
  if (isNotFound(employee.error)) return <NotFoundState listName="funcionários" listHref={EMPLOYEES_PATH} />;
  const title = employee.data ? `Editar ${nameOf(employee.data)}` : "Editar funcionário";
  return (
    <div className="mx-auto w-full max-w-2xl">
      <DocumentTitle title={title} />
      <PageHeader title={title} breadcrumb={<PageBreadcrumb trail={TRAIL} current={title} />} />
      {employee.data ? (
        <EmployeeEditForm employee={employee.data} />
      ) : employee.error ? (
        <ErrorAlert message={errorMessage(employee.error)} onRetry={() => void employee.refetch()} />
      ) : (
        <div role="status" aria-busy="true" className="flex flex-col gap-6">
          <span className="sr-only">Carregando…</span>
          <Skeleton className="h-24" />
          <Skeleton className="h-40" />
        </div>
      )}
    </div>
  );
}

export function EmployeeCreatePage() {
  const canCreate = useCan("employee:create");
  return canCreate ? <EmployeeCreate /> : <ForbiddenState />;
}

export function EmployeeEditPage({ id }: { id: string }) {
  const canUpdate = useCan("employee:update");
  return canUpdate ? <EmployeeEdit id={id} /> : <ForbiddenState />;
}
