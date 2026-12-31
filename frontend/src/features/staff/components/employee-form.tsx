"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { Info } from "lucide-react";
import { useEffect, useRef, useState, type RefObject } from "react";
import {
  useForm,
  useWatch,
  type ControllerRenderProps,
  type FieldValues,
  type Resolver,
  type UseFormReturn,
} from "react-hook-form";

import { DateInput } from "@/components/shared/date-input";
import { DocumentInput } from "@/components/shared/document-input";
import { DocumentTitle } from "@/components/shared/document-title";
import { EarlierRecordActions } from "@/components/shared/earlier-record-actions";
import { ErrorAlert } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { Form } from "@/components/shared/form";
import { FormActions } from "@/components/shared/form-actions";
import { FormField, type FieldControlProps } from "@/components/shared/form-field";
import { EmptyValue, Money, Phone } from "@/components/shared/formatted-values";
import { LabeledValue, LabeledValueList } from "@/components/shared/labeled-value";
import { NotFoundState } from "@/components/shared/not-found-state";
import { PageBreadcrumb } from "@/components/shared/page-breadcrumb";
import { PageHeader } from "@/components/shared/page-header";
import { PhoneInput } from "@/components/shared/phone-input";
import { StepForm, type StepDefinition } from "@/components/shared/step-form";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { FieldLegend, FieldSet } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { RadioGroup } from "@/components/ui/radio-group";
import { Skeleton } from "@/components/ui/skeleton";
import { Textarea } from "@/components/ui/textarea";
import { useActiveCompany, useCan } from "@/lib/account/active-company-context";
import { getActiveCompanyId } from "@/lib/active-company";
import { ApiError, errorMessage, isApiError } from "@/lib/api/api-error";
import { REGISTER_KEY_ERRORS, RENEWED_CODE, isLostAnswer, mayHaveBeenSaved, useRegisterKey } from "@/lib/api/register-key";
import { sayReadError } from "@/lib/api/say-read-error";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { formatDocument } from "@/lib/formatters";
import { normalizeDocument } from "@/lib/masks";
import { LONG_TOAST_DURATION, notify } from "@/lib/notify";
import { PARTNER_TYPE_LABELS, type Partner } from "@/lib/records/partners";
import { useFormRouter } from "@/lib/use-form-router";
import { useRegisterOutcome } from "@/lib/use-register-outcome";
import { checkDocument } from "@/lib/validators";

import {
  EMPLOYEE_PARTNER_FORM,
  REGISTER_PARTNER_PATH,
  employeeQueryOptions,
  findPartnerByDocument,
  useEmployee,
  useEmployees,
  useRegisterEmployee,
  useSavePartner,
  useUpdateEmployee,
  type Employee,
  type UpdateEmployeeBody,
} from "../api/employees";
import { salaryKeys, staffKeys } from "../api/keys";
import { usePreviousMonthCheck, useSalaryPreview, type SalaryPreview, type SalaryPreviewParams } from "../api/salary";
import { PREVIEW_FAILED_CODE, PREVIEW_FAILED_TEXT, UNANSWERED_CODE } from "../lib/previous-month";
import { useSalaryAccess } from "../lib/salary-access";
import {
  DIARISTA_ONLY_TEXT,
  NO_SALARY_TEXT,
  alreadyInFinanceText,
  dueRuleText,
  launchNoteText,
  monthText,
  monthsListText,
  paidNoteText,
  previewDatesText,
  proportionalNoteText,
  salaryIsSet,
  workedDaysText,
} from "../lib/salary";
import {
  LAUNCH_PENDING_CODE,
  LAUNCH_PENDING_TEXT,
  PROPORTIONAL_KEPT_TEXT,
  STARTS_FIELD,
  changedMonthsToast,
  changesAdmissionMonth,
  startsDate,
} from "../lib/salary-change";
import { CostCenterField } from "./cost-center-field";
import { ExpectedToPunchField } from "./expected-to-punch-field";
import { PaidMonthsDialog, type PaidMonthsResult } from "./paid-months-dialog";
import { PreviousMonthField } from "./previous-month-field";
import { InfoAlert, SalaryFields } from "./salary-fields";
import { SalaryStartField } from "./salary-start-field";
import {
  EMPLOYEES_PATH,
  KIND_LABELS,
  employeeHref,
  firstName,
  nameOf,
  startLabel,
} from "../lib/labels";
import { isForbidden, isNotFound } from "../lib/page-errors";
import { todayIn } from "../lib/time";
import {
  employeeEditSchema,
  employeeSchema,
  type EmployeeEditInput,
  type EmployeeEditValues,
  type EmployeeInput,
  type EmployeeValues,
  type SalaryKind,
} from "../schemas/staff-schemas";
import { ProblemAlert, problemOf, type Problem } from "./dialog-parts";
import { RadioChoice } from "./radio-choice";
import { TextLink } from "@/components/shared/text-link";

const TRAIL = [{ label: "Funcionários", href: EMPLOYEES_PATH }] as const;
const CALENDAR_DATE = /^\d{4}-\d{2}-\d{2}$/;
const TITLE = "Cadastrar funcionário";
const KIND_LINE = "Para trocar o tipo depois de salvar, use Mudar tipo na página do funcionário.";
const DAY_LABORER_LINE = "Ele continua ativo nos dias em que não vem. Desligue só quando ele não voltar.";
const DOCUMENT_IN_USE =
  "Já existe um parceiro com este CPF nesta companhia. Confira o CPF; se estiver certo, peça a quem tem acesso a Parceiros para marcá-lo como Funcionário.";
const PARTNER_PERMISSION = "O cadastro de parceiros pede outra permissão. Fale com um dono da companhia.";

const API_ERRORS: ApiErrorOptions<EmployeeInput> = {
  codes: {
    partner_document_in_use: "document",
    partner_not_employee: "alert",
    employee_exists: "alert",
    forbidden: "none",
    partner_forbidden: "alert",
    not_found: "alert",
    conflict: "alert",
    [UNANSWERED_CODE]: "alert",
    [PREVIEW_FAILED_CODE]: "alert",
    ...REGISTER_KEY_ERRORS,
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
  salary: null,
  pay_day: "",
  salary_category_id: "",
  previous_month_paid: "paid",
  expected_to_punch: null,
  cost_center_id: null,
};

function previousMonthOf(month: string): string {
  const [year, number] = month.split("-").map(Number);
  return number === 1 ? `${year - 1}-12` : `${year}-${String(number - 1).padStart(2, "0")}`;
}

function nextMonthOf(month: string): string {
  const [year, number] = month.split("-").map(Number);
  return number === 12 ? `${year + 1}-01` : `${year}-${String(number + 1).padStart(2, "0")}`;
}

function informedPaidText(employee: Employee): string {
  return employee.salary_informed_paid_month
    ? ` Salário de ${monthText(employee.salary_informed_paid_month)} informado como pago.`
    : "";
}

function OverdueMonthAlert({ month }: { month: SalaryPreview["months"][number] | undefined }) {
  if (!month?.overdue) return null;
  return (
    <InfoAlert>
      {`O vencimento de ${monthText(month.due_on.slice(0, 7))} já passou. O salário de ${monthText(month.reference_month)} entra como vencido, ${month.worked_days ? `proporcional a ${workedDaysText(month)}` : "no valor cheio"}.`}
    </InfoAlert>
  );
}

function ProportionalMonthAlert({ preview, salary }: { preview: SalaryPreview | undefined; salary: number | null }) {
  const text = proportionalNoteText(preview?.months ?? [], salary);
  return text ? <InfoAlert>{text}</InfoAlert> : null;
}

function SalaryPreviewError({ preview }: { preview: ReturnType<typeof useSalaryPreview> }) {
  return preview.isError ? <ErrorAlert message={PREVIEW_FAILED_TEXT} onRetry={() => void preview.refetch()} /> : null;
}

function kindOf(value: string): SalaryKind {
  return value === "registered" || value === "contractor" ? value : "day_laborer";
}

function useLastSalaryCategory(enabled: boolean, companyId: string | undefined): string | null {
  const list = useEmployees({ status: "all", per_page: 100 }, { enabled, companyId });
  const latest = [...(list.data?.data ?? [])]
    .filter((employee) => employee.salary_category_id)
    .sort((a, b) => b.created_at.localeCompare(a.created_at))[0];
  return latest?.salary_category_id ?? null;
}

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
  const router = useFormRouter();
  const canReadEmployees = useCan("employee:read");
  const leavePath = canReadEmployees ? EMPLOYEES_PATH : "/";
  const queryClient = useQueryClient();
  const canReadPartner = useCan("partner:read");
  const savePartner = useSavePartner();
  const { companyId, renew: renewKey } = useRegisterKey(REGISTER_PARTNER_PATH, EMPLOYEE_PARTNER_FORM);
  const outcome = useRegisterOutcome();
  const register = useRegisterEmployee();
  const saved = useRef<Partner | null>(null);
  const answerLostFor = useRef<string | null>(null);
  const [failure, setFailure] = useState<{ code: string; partnerId: string; salary: boolean } | null>(null);
  const refocusStep = useRef(false);
  const forbiddenRef = useRef<HTMLDivElement>(null);
  const { canSet: canSetSalary } = useSalaryAccess();
  const resolver: Resolver<EmployeeInput, unknown, EmployeeValues> = (values, context, options) => {
    const found = queryClient.getQueryData<Partner | null>(partnerSearchKey(normalizeDocument(values.document))) != null;
    return zodResolver(employeeSchema({ dayLaborer: values.kind === "day_laborer", found }))(values, context, options);
  };
  const form = useForm<EmployeeInput, unknown, EmployeeValues>({
    resolver,
    mode: "onTouched",
    defaultValues: { ...EMPTY, kind: canSetSalary ? "registered" : "day_laborer", admitted_on: todayIn() },
    shouldUnregister: false,
  });
  const admittedOn = useWatch({ control: form.control, name: "admitted_on" });
  const payDay = useWatch({ control: form.control, name: "pay_day" });
  const typedSalary = useWatch({ control: form.control, name: "salary" });
  const previousMonthPaid = useWatch({ control: form.control, name: "previous_month_paid" });
  const salaryKind: SalaryKind = kindOf(useWatch({ control: form.control, name: "kind" }));
  const withSalary = canSetSalary && salaryKind !== "day_laborer";
  const lastUsed = useLastSalaryCategory(canSetSalary, companyId);
  useEffect(() => {
    if (failure?.code === "forbidden") forbiddenRef.current?.focus();
  }, [failure]);
  useEffect(() => {
    if (!refocusStep.current || salaryKind !== "day_laborer") return;
    refocusStep.current = false;
    requestAnimationFrame(() => window.document.querySelector<HTMLElement>('form h2[tabindex="-1"]')?.focus());
  }, [salaryKind]);
  useEffect(() => {
    if (lastUsed && form.getValues("salary_category_id") === "") form.setValue("salary_category_id", lastUsed);
  }, [lastUsed, form]);
  const document = useWatch({ control: form.control, name: "document" });
  const kind = useWatch({ control: form.control, name: "kind" });
  const name = useWatch({ control: form.control, name: "name" });
  const normalized = normalizeDocument(document);
  const searchable = canReadPartner && checkDocument(normalized) === "valid";
  const search = useQuery({
    queryKey: partnerSearchKey(normalized),
    queryFn: ({ signal }) => findPartnerByDocument(normalized, companyId, signal),
    enabled: searchable,
    staleTime: 30_000,
  });
  const partner = searchable ? (search.data ?? null) : null;
  const previewParams = withSalary && CALENDAR_DATE.test(admittedOn) && (salaryKind === "registered" || payDay !== "")
    ? { kind: salaryKind, admitted_on: admittedOn, ...(salaryKind === "contractor" ? { pay_day: Number(payDay) } : {}), ...(partner ? { partner_id: partner.id } : {}), ...(previousMonthPaid === "unpaid" ? { previous_month_paid: false } : {}) }
    : null;
  const preview = useSalaryPreview(previewParams, companyId);
  const checkPreviousMonth = usePreviousMonthCheck(companyId);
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

  const forbiddenAlert =
    failure?.code === "forbidden" ? (
      <Alert variant="destructive" role="alert" ref={forbiddenRef} tabIndex={-1}>
        <AlertDescription className="flex flex-col items-start gap-2">
          {failure.salary ? (
            <>
              <p>
                Você não tem mais permissão para informar o salário. Seus dados continuam aqui; você pode cadastrar
                como Diarista ou sair.
              </p>
              <Button
                type="button"
                variant="outline"
                onClick={() => {
                  setFailure(null);
                  refocusStep.current = true;
                  form.setValue("kind", "day_laborer");
                }}
              >
                Cadastrar como Diarista
              </Button>
            </>
          ) : (
            <p>Você não tem permissão para cadastrar funcionários.</p>
          )}
        </AlertDescription>
      </Alert>
    ) : null;

  const existingEmployee =
    failure?.code !== "employee_exists" ? null : canReadEmployees ? (
      <TextLink href={`${EMPLOYEES_PATH}?parceiro=${failure.partnerId}&situacao=all`} className="self-start">
        Ver os funcionários
      </TextLink>
    ) : (
      <p className="text-sm">Peça a quem vê Funcionários para conferir.</p>
    );

  const earlierRecord = (
    <EarlierRecordActions
      href={canReadPartner ? "/parceiros" : undefined}
      label="Ver parceiros"
      onRegisterAsNew={renewKey}
    />
  );

  const previousMonth = previousMonthOf(todayIn().slice(0, 7));
  const launchedMonths = preview.data?.months.map((month) => month.reference_month) ?? [
    previousMonth,
    nextMonthOf(previousMonth),
  ];

  const steps: StepDefinition<EmployeeInput>[] = [
    {
      id: "pessoa",
      title: "A pessoa",
      fields: ["document", "name", "phone"],
      sensitive: [{ name: "document", label: "CPF ou CNPJ" }],
      render: () => (
        <div className="flex flex-col gap-4">
          <FormField
            control={form.control}
            name="document"
            label="CPF ou CNPJ"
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
      fields: ["kind", "job_title", "admitted_on", "expected_to_punch", "cost_center_id", "notes"],
      render: () => (
        <div className="flex flex-col gap-4">
          {withSalary ? null : earlierRecord}
          {withSalary ? null : forbiddenAlert}
          {withSalary ? null : existingEmployee}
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
                  {canSetSalary ? (
                    <>
                      <RadioChoice value="registered" label="Registrado" description="CLT. Salário fixo por mês." />
                      <RadioChoice
                        value="contractor"
                        label="PJ"
                        description="Presta serviço por uma empresa (CNPJ). Salário fixo por mês."
                      />
                    </>
                  ) : null}
                  <RadioChoice value="day_laborer" label="Diarista" description="Paga por dia trabalhado." />
                </RadioGroup>
                {canSetSalary ? null : (
                  <p className="flex items-start gap-2 text-sm text-muted-foreground">
                    <Info aria-hidden="true" className="mt-0.5 size-4 shrink-0" />
                    {DIARISTA_ONLY_TEXT}
                  </p>
                )}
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
          <ExpectedToPunchField control={form.control} kind={kind} />
          {dayLaborer ? null : <CostCenterField control={form.control} />}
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
    {
      id: "salario",
      title: "O salário",
      fields: ["salary", "pay_day", "salary_category_id", "previous_month_paid"],
      sensitive: [{ name: "salary", label: "Salário" }],
      appliesWhen: (values) => canSetSalary && kindOf(values.kind) !== "day_laborer",
      render: () => (
        <div className="flex flex-col gap-4">
          {earlierRecord}
          {forbiddenAlert}
          {existingEmployee}
          <SalaryFields control={form.control} kind={salaryKind} autoFocusSalary />
          {preview.data?.previous_month ? (
            <PreviousMonthField control={form.control} month={preview.data.previous_month} />
          ) : null}
          <SalaryPreviewError preview={preview} />
          {preview.data && preview.data.months.length > 0 ? (
            <InfoAlert>
              {`Vencimentos: ${previewDatesText(preview.data.months)}.`}
              {preview.data.paid_reference_month ? ` ${paidNoteText(preview.data.paid_reference_month)}` : ""}
            </InfoAlert>
          ) : null}
          <ProportionalMonthAlert preview={preview.data} salary={typeof typedSalary === "number" ? typedSalary : null} />
          <OverdueMonthAlert month={preview.data?.months[0]} />
          <InfoAlert>{launchNoteText(launchedMonths)}</InfoAlert>
          {preview.data?.already_in_finance?.length ? (
            <InfoAlert>{alreadyInFinanceText(preview.data.already_in_finance)}</InfoAlert>
          ) : null}
        </div>
      ),
    },
  ];

  const ensurePartner = async (values: EmployeeValues): Promise<Partner> => {
    if (saved.current && saved.current.document === values.document) return saved.current;
    const existing = canReadPartner
      ? await queryClient.fetchQuery({
          queryKey: partnerSearchKey(values.document),
          queryFn: ({ signal }) => findPartnerByDocument(values.document, companyId, signal),
          staleTime: 30_000,
          networkMode: "always",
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
      if (error.status === 403) {
        throw new ApiError({ ...error, code: "partner_forbidden", message: `${error.message} ${PARTNER_PERMISSION}` });
      }
      if (error.code === "not_found" || mayHaveBeenSaved(error)) {
        void queryClient.invalidateQueries({ queryKey: partnerSearchKey(values.document) });
      }
      if (outcome.refusedAfterLeaving(error)) throw new ApiError({ status: 422, code: RENEWED_CODE, message: "" });
      throw error;
    }
    return saved.current;
  };

  const onSubmit = async (values: EmployeeValues) => {
    setFailure(null);
    let previousMonthAsked = false;
    if (previewParams && values.salary !== null) {
      try {
        previousMonthAsked = await checkPreviousMonth(previewParams, preview.data);
      } catch (error) {
        if (isApiError(error) && error.status === 403) {
          setFailure({ code: "forbidden", partnerId: "", salary: error.reason === "salary_permission" });
        }
        throw error;
      }
    }
    const person = await ensurePartner(values);
    try {
      const employee = await register.mutateAsync({
        partner_id: person.id,
        kind: values.kind,
        job_title: values.job_title,
        admitted_on: values.admitted_on,
        notes: values.notes,
        ...(values.expected_to_punch !== null ? { expected_to_punch: values.expected_to_punch } : {}),
        ...(values.cost_center_id && !dayLaborer ? { cost_center_id: values.cost_center_id } : {}),
        ...(withSalary && values.salary !== null
          ? {
              salary: values.salary,
              ...(values.pay_day !== null ? { pay_day: values.pay_day } : {}),
              ...(values.salary_category_id ? { salary_category_id: values.salary_category_id } : {}),
              ...(previousMonthAsked ? { previous_month_paid: values.previous_month_paid === "paid" } : {}),
            }
          : {}),
      });
      notify.success(`Funcionário cadastrado.${informedPaidText(employee)}`);
      const activeCompanyId = getActiveCompanyId();
      const companyChanged = Boolean(activeCompanyId) && activeCompanyId !== companyId;
      router.push(canReadEmployees && !companyChanged ? employeeHref(employee.id) : leavePath);
    } catch (error) {
      const lost = isLostAnswer(error);
      if (lost) answerLostFor.current = person.id;
      if (!isApiError(error)) throw error;
      if (error.code === UNANSWERED_CODE) void queryClient.invalidateQueries({ queryKey: salaryKeys.preview(previewParams) });
      setFailure({ code: error.code, partnerId: person.id, salary: error.reason === "salary_permission" });
      if (error.code === "invalid" || error.status === 401) throw error;
      if (error.code === "employee_exists") {
        if (answerLostFor.current !== person.id) throw error;
        throw new ApiError({
          ...error,
          message: `${person.name} já está em Funcionários. Não sabemos se foi pelo envio anterior: confira se o cargo, a admissão e o salário são os que você informou.`,
        });
      }
      const employeeText = lost ? "não sabemos se o funcionário também foi" : "o funcionário não";
      throw new ApiError({ ...error, message: `O cadastro de ${person.name} foi salvo, mas ${employeeText}. ${error.message}` });
    }
  };

  return (
    <div className="mx-auto w-full max-w-2xl">
      <DocumentTitle title={TITLE} />
      <PageHeader title={TITLE} breadcrumb={<PageBreadcrumb trail={canReadEmployees ? TRAIL : [{ label: TRAIL[0].label }]} current={TITLE} />} />
      <StepForm
        form={form}
        steps={steps}
        mode="steps"
        formId="funcionario"
        draftVersion={3}
        filledByForm={["salary_category_id"]}
        submitLabel={TITLE}
        pendingLabel="Cadastrando…"
        apiErrors={API_ERRORS}
        onCancel={() => router.push(leavePath)}
        onSubmit={onSubmit}
      />
    </div>
  );
}

function showToast(text: string, long: boolean) {
  if (long) notify.success(text, { duration: LONG_TOAST_DURATION });
  else notify.success(text);
}

function editDefaults(employee: Employee): EmployeeEditInput {
  return {
    job_title: employee.job_title,
    admitted_on: employee.admitted_on,
    notes: employee.notes ?? "",
    salary: employee.salary ?? null,
    pay_day: employee.pay_day ? String(employee.pay_day) : "",
    salary_category_id: employee.salary_category_id ?? "",
    starts_month: todayIn().slice(0, 7),
    previous_month_paid: "paid",
    expected_to_punch: employee.expected_to_punch ?? null,
    cost_center_id: employee.cost_center_id ?? null,
  };
}

function SalarySection({
  employee,
  form,
  editable,
  canSet,
  pending,
  pendingRef,
  today,
  previewParams,
  preview,
}: {
  employee: Employee;
  form: UseFormReturn<EmployeeEditInput, unknown, EmployeeEditValues>;
  editable: boolean;
  canSet: boolean;
  pending: Problem | null;
  pendingRef: RefObject<HTMLDivElement | null>;
  today: string;
  previewParams: SalaryPreviewParams | null;
  preview: ReturnType<typeof useSalaryPreview>;
}) {
  const kind = kindOf(employee.kind);
  const terminated = employee.terminated_on !== null;
  const set = salaryIsSet(employee);
  const typedSalary = useWatch({ control: form.control, name: "salary" });
  const changing = set && typeof typedSalary === "number" && typedSalary !== employee.salary;
  return (
    <section aria-labelledby="salario" className="flex flex-col gap-4">
      <h2 id="salario" className="text-lg font-semibold">
        Salário
      </h2>
      {!set && !terminated ? (
        <InfoAlert>{canSet ? NO_SALARY_TEXT : "Este funcionário ainda não tem salário."}</InfoAlert>
      ) : null}
      {pending ? (
        <div ref={pendingRef} tabIndex={-1} className="outline-none">
          <ProblemAlert problem={pending} />
        </div>
      ) : null}
      {editable ? (
        <>
          <SalaryFields
            control={form.control}
            kind={kind}
            afterSalary={changing ? <SalaryStartField control={form.control} today={today} /> : null}
            dayNote={set && kind === "contractor" ? "Mudar o dia vale só para os meses ainda não lançados." : undefined}
          />
          {preview.data && preview.data.months.length > 0 ? (
            <InfoAlert>
              {`Vencimentos: ${previewDatesText(preview.data.months)}.`}
              {preview.data.paid_reference_month ? ` ${paidNoteText(preview.data.paid_reference_month)}` : ""}
            </InfoAlert>
          ) : null}
          <ProportionalMonthAlert preview={preview.data} salary={typeof typedSalary === "number" ? typedSalary : null} />
          <OverdueMonthAlert month={set ? undefined : preview.data?.months[0]} />
          {!set ? <p className="text-sm text-muted-foreground">Deixe os três campos em branco para salvar sem salário.</p> : null}
        </>
      ) : (
        <>
          <LabeledValueList>
            <LabeledValue label="Salário mensal bruto" value={employee.salary != null ? <Money value={employee.salary} /> : <EmptyValue />} />
            <LabeledValue label="Dia do pagamento" value={dueRuleText(employee).replace("vence", "Vencimento:")} />
            <LabeledValue label="Categoria do salário" value={employee.salary_category_name ?? <EmptyValue />} />
          </LabeledValueList>
          {terminated ? <p className="text-sm text-muted-foreground">Funcionário desligado: nenhum mês novo é lançado.</p> : null}
        </>
      )}
      {previewParams && preview.data?.previous_month ? (
        <PreviousMonthField control={form.control} month={preview.data.previous_month} />
      ) : null}
      <SalaryPreviewError preview={preview} />
    </section>
  );
}

function EmployeeEditForm({ employee }: { employee: Employee }) {
  const router = useFormRouter();
  const queryClient = useQueryClient();
  const companyId = useActiveCompany()?.company.id;
  const update = useUpdateEmployee(employee.id, companyId);
  const { canSee, canSet } = useSalaryAccess();
  const [problem, setProblem] = useState<Problem | null>(null);
  const [pending, setPending] = useState<Problem | null>(null);
  const [paid, setPaid] = useState<(PaidMonthsResult & { toast: string; long: boolean }) | null>(null);
  const pendingRef = useRef<HTMLDivElement>(null);
  const [today] = useState(() => todayIn());
  const kind = kindOf(employee.kind);
  const dayLaborer = kind === "day_laborer";
  const terminated = employee.terminated_on !== null;
  const showSalary = canSee && !dayLaborer;
  const salaryEditable = showSalary && canSet && !terminated;
  const form = useForm<EmployeeEditInput, unknown, EmployeeEditValues>({
    resolver: zodResolver(
      employeeEditSchema({
        kind,
        salaryEditable,
        salarySet: salaryIsSet(employee),
        savedSalary: employee.salary ?? null,
        today: today.slice(0, 7),
      }),
    ),
    mode: "onTouched",
    defaultValues: editDefaults(employee),
  });

  const set = salaryIsSet(employee);
  const typedAdmission = useWatch({ control: form.control, name: "admitted_on" });
  const payDay = useWatch({ control: form.control, name: "pay_day" });
  const previousMonthPaid = useWatch({ control: form.control, name: "previous_month_paid" });
  const admittedOn = CALENDAR_DATE.test(typedAdmission) ? typedAdmission : employee.admitted_on;
  const movedBack = showSalary && canSet && set && admittedOn < employee.admitted_on;
  const previewParams =
    ((salaryEditable && !set) || movedBack) && (kind === "registered" || payDay !== "")
      ? {
          kind,
          admitted_on: admittedOn,
          employee_id: employee.id,
          ...(kind === "contractor" ? { pay_day: Number(payDay) } : {}),
          ...(previousMonthPaid === "unpaid" ? { previous_month_paid: false } : {}),
        }
      : null;
  const preview = useSalaryPreview(previewParams, companyId);
  const checkPreviousMonth = usePreviousMonthCheck(companyId);

  useEffect(() => {
    if (pending) pendingRef.current?.focus();
  }, [pending]);

  const leave = () => router.push(employeeHref(employee.id));

  const onSubmit = async (values: EmployeeEditValues) => {
    setProblem(null);
    setPending(null);
    const salaryChanged =
      salaryEditable && salaryIsSet(employee) && values.salary !== null && values.salary !== employee.salary;
    const previousMonthAsked =
      previewParams !== null && (movedBack || values.salary !== null) && (await checkPreviousMonth(previewParams, preview.data));
    const body: UpdateEmployeeBody = {
      ...(values.job_title !== employee.job_title ? { job_title: values.job_title } : {}),
      ...(values.admitted_on !== employee.admitted_on ? { admitted_on: values.admitted_on } : {}),
      ...(values.notes !== employee.notes ? { notes: values.notes } : {}),
      ...(values.expected_to_punch !== (employee.expected_to_punch ?? null) ? { expected_to_punch: values.expected_to_punch } : {}),
      ...(values.cost_center_id !== (employee.cost_center_id ?? null) ? { cost_center_id: values.cost_center_id } : {}),
      ...(salaryEditable && values.salary !== null && values.salary !== employee.salary ? { salary: values.salary } : {}),
      ...(salaryChanged ? { salary_starts_reference_month: startsDate(values.starts_month) } : {}),
      ...(salaryEditable && values.pay_day !== null && values.pay_day !== employee.pay_day ? { pay_day: values.pay_day } : {}),
      ...(salaryEditable && values.salary_category_id && values.salary_category_id !== employee.salary_category_id
        ? { salary_category_id: values.salary_category_id }
        : {}),
      ...(previousMonthAsked ? { previous_month_paid: values.previous_month_paid === "paid" } : {}),
      version: employee.version,
    };
    let saved;
    try {
      saved = await update.mutateAsync(body);
    } catch (error) {
      if (isApiError(error) && error.code === UNANSWERED_CODE) {
        void queryClient.invalidateQueries({ queryKey: salaryKeys.preview(previewParams) });
      }
      if (isApiError(error) && error.code === "conflict") setProblem(problemOf(error));
      if (isApiError(error) && error.code === LAUNCH_PENDING_CODE) {
        setPending({ variant: "destructive", message: errorMessage(error) || LAUNCH_PENDING_TEXT });
      }
      throw error;
    }
    const launched = (saved.employee.launched_months ?? []).map((month) => month.reference_month);
    const informed = previousMonthAsked ? informedPaidText(saved.employee) : "";
    const toast =
      salaryChanged && values.salary !== null && saved.change.changedMonths.length > 0
        ? `${changedMonthsToast(saved.change.changedMonths, values.salary)}${changesAdmissionMonth(saved.change.changedMonths, values.admitted_on) ? ` ${PROPORTIONAL_KEPT_TEXT}` : ""}`
        : launched.length > 0
          ? `Alterações salvas. Salário de ${monthsListText(launched)} lançado.${informed}`
          : `Alterações salvas.${informed}`;
    const long = salaryChanged && saved.change.changedMonths.length > 0;
    if (salaryChanged && values.salary !== null && saved.change.paidAtOldAmount) {
      setPaid({
        firstName: firstName(nameOf(employee)),
        amount: values.salary,
        startMonth: values.starts_month,
        paid: saved.change.paidAtOldAmount,
        toast,
        long,
      });
      return;
    }
    showToast(toast, long);
    leave();
  };

  const finishPaid = () => {
    const toast = paid?.toast ?? "Alterações salvas.";
    const long = paid?.long ?? false;
    setPaid(null);
    showToast(toast, long);
    leave();
  };

  const refresh = async () => {
    const fresh = await queryClient.fetchQuery({ ...employeeQueryOptions(employee.id), staleTime: 0 }).catch(sayReadError);
    if (!fresh) return;
    form.reset(editDefaults(fresh));
    setProblem(null);
  };

  return (
    <>
      <Form
        form={form}
        onSubmit={onSubmit}
        apiErrors={{
          codes: {
            conflict: "none",
            month_closed: "alert",
            [LAUNCH_PENDING_CODE]: "none",
            [UNANSWERED_CODE]: "alert",
            [PREVIEW_FAILED_CODE]: "alert",
          },
          fields: { [STARTS_FIELD]: "starts_month" },
        }}
        className="gap-8"
      >
        {problem ? <ProblemAlert problem={problem} onRefresh={() => void refresh()} /> : null}
      <section aria-labelledby="pessoa" className="flex flex-col gap-4">
        <h2 id="pessoa" className="text-lg font-semibold">
          A pessoa
        </h2>
        <LabeledValueList>
          <LabeledValue label="Nome" value={nameOf(employee)} />
          <LabeledValue label="CPF ou CNPJ" value={formatDocument(employee.partner_document)} />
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
        <p className="text-sm text-muted-foreground">Para trocar o tipo, use Mudar tipo na página do funcionário.</p>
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
        <ExpectedToPunchField control={form.control} kind={employee.kind} />
        {employee.kind === "day_laborer" ? null : <CostCenterField control={form.control} />}
        <FormField control={form.control} name="notes" label="Observações" optional render={NotesControl} />
      </section>
      {showSalary ? <SalarySection
          employee={employee}
          form={form}
          editable={salaryEditable}
          canSet={canSet}
          pending={pending}
          pendingRef={pendingRef}
          today={today.slice(0, 7)}
          previewParams={previewParams}
          preview={preview}
        /> : null}
      <FormActions submitLabel="Salvar" pendingLabel="Salvando…" onCancel={leave} />
      </Form>
      <PaidMonthsDialog result={paid} onDone={finishPaid} />
    </>
  );
}

function EmployeeEdit({ id }: { id: string }) {
  const employee = useEmployee(id);
  if (employee.isLoadingError && isForbidden(employee.error)) return <ForbiddenState />;
  if (employee.isLoadingError && isNotFound(employee.error)) return <NotFoundState listName="funcionários" listHref={EMPLOYEES_PATH} />;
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
  const companyId = useActiveCompany()?.company.id;
  return canCreate ? <EmployeeCreate key={companyId} /> : <ForbiddenState />;
}

export function EmployeeEditPage({ id }: { id: string }) {
  const canUpdate = useCan("employee:update");
  return canUpdate ? <EmployeeEdit id={id} /> : <ForbiddenState />;
}
