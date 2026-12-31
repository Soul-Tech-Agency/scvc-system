"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useQueryClient } from "@tanstack/react-query";
import { Info } from "lucide-react";
import Link from "next/link";
import { useRouter } from "next/navigation";
import { useRef, useState } from "react";
import { useForm, useFormState, useWatch, type UseFormReturn } from "react-hook-form";

import { ActionsMenu } from "@/components/shared/actions-menu";
import { DateInput } from "@/components/shared/date-input";
import { DocumentTitle } from "@/components/shared/document-title";
import { EarlierRecordActions } from "@/components/shared/earlier-record-actions";
import { ErrorAlert } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { FormField } from "@/components/shared/form-field";
import { LabeledValue, LabeledValueList } from "@/components/shared/labeled-value";
import { NotFoundState } from "@/components/shared/not-found-state";
import { NumberTextInput } from "@/components/shared/number-text-input";
import { PageBreadcrumb } from "@/components/shared/page-breadcrumb";
import { PageHeader } from "@/components/shared/page-header";
import { RadioField } from "@/components/shared/radio-field";
import { StepForm, type StepDefinition, type StepSubmitContext } from "@/components/shared/step-form";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { useActiveCompany, useCan } from "@/lib/account/active-company-context";
import { isForbidden } from "@/lib/account/refresh-permissions";
import { getActiveCompanyId } from "@/lib/active-company";
import { ApiError, errorMessage, isApiError } from "@/lib/api/api-error";
import {
  ALREADY_SAVED_MESSAGE,
  REGISTER_KEY_ERRORS,
  RENEWED_CODE,
  isFirstAnswerLost,
  useRegisterKey,
} from "@/lib/api/register-key";
import { sayReadError } from "@/lib/api/say-read-error";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { formatCalendarDate } from "@/lib/formatters";
import { notify } from "@/lib/notify";
import { addDays, todayInBrasilia } from "@/lib/period";
import { useFormRouter } from "@/lib/use-form-router";
import { useRegisterOutcome } from "@/lib/use-register-outcome";
import { isCalendarDate } from "@/lib/validators";

import { isCurrent, refKey } from "../api/people";
import {
  REGISTER_ROUTINE_PATH,
  routineQueryOptions,
  useRegisterRoutine,
  useRoutine,
  useUpdateRoutine,
  type Routine,
} from "../api/routines";
import { REFRESH_LABEL, ROUTINES_PATH, TEXT_MAX, TODAY_PATH, auditHref } from "../lib/labels";
import { nextDueDays, recurrenceText } from "../lib/routines";
import {
  emptyRoutine,
  recurrenceOf,
  registerRoutineBodyOf,
  routineInputOf,
  routineSchema,
  updateRoutineBodyOf,
  type RoutineInput,
  type RoutineValues,
} from "../schemas/routine-schema";
import { MAX_RESPONSIBLES, TASK_MESSAGES } from "../schemas/task-schema";
import { ChecklistItemsField } from "./checklist-items-field";
import { AreaAndSectorFields, FormSkeleton, TopAlert } from "./form-parts";
import { RemoveRoutineDialog } from "./remove-routine-dialog";
import { ResponsibleCombobox } from "./responsible-combobox";
import { ResponsibleNames } from "./responsible-names";
import { WeekdaysField } from "./weekdays-field";

export const ROUTINE_FORM_TEXTS = {
  newTitle: "Nova rotina",
  responsiblesHelp:
    "Quem tem acesso vê as execuções em Hoje. Quem está sem acesso não vê: quem pode alterar rotinas conclui por ele.",
  weekdaysShown: "Campos de dias da semana mostrados.",
  consequence: "A rotina aparece em Hoje de cada responsável nos dias previstos.",
  noAreas: "A companhia ainda não tem áreas. Cadastre as áreas para cadastrar rotinas.",
  registered: "Rotina cadastrada.",
  saved: "Alterações salvas.",
  fromTomorrow: "As mudanças valem a partir de amanhã. A execução de hoje, se houver, continua como estava.",
  readOnly: "Você pode ver estes dados, mas não pode alterá-los.",
};

const KIND_OPTIONS = [
  { value: "daily", label: "Todo dia" },
  { value: "every_n_days", label: "A cada alguns dias" },
  { value: "weekly", label: "Em dias da semana" },
] as const satisfies readonly { value: RoutineInput["kind"]; label: string }[];

const FORM_ID = "rotina";
const DRAFT_VERSION = 1;
const TRAIL = [{ label: "Rotinas", href: ROUTINES_PATH }] as const;
const API_FIELDS = { recurrence: "kind" } as const;
const LIMIT_CODE = "routine_limit";

const API_ERRORS: ApiErrorOptions<RoutineInput> = {
  fields: API_FIELDS,
  codes: { forbidden: "alert", [LIMIT_CODE]: "alert", ...REGISTER_KEY_ERRORS },
};

const EDIT_API_ERRORS: ApiErrorOptions<RoutineInput> = {
  fields: API_FIELDS,
  codes: { forbidden: "alert", not_found: "alert", conflict: "none" },
};

type RoutineForm = UseFormReturn<RoutineInput, unknown, RoutineValues>;

function RoutineFields({ form, current }: { form: RoutineForm; current: Routine | null }) {
  return (
    <>
      <FormField
        control={form.control}
        name="title"
        label="Rotina"
        render={({ field, controlProps }) => (
          <Input {...controlProps} {...field} maxLength={TEXT_MAX} autoComplete="off" className="max-md:h-11" />
        )}
      />
      <AreaAndSectorFields current={current} noAreasText={ROUTINE_FORM_TEXTS.noAreas} />
    </>
  );
}

function DueDays({ form, from }: { form: RoutineForm; from: string }) {
  const [kind, every_days, weekdays, start] = useWatch({
    control: form.control,
    name: ["kind", "every_days", "weekdays", "start_date"],
  });
  const days = isCalendarDate(start) ? nextDueDays(recurrenceOf({ kind, every_days, weekdays }), start, from) : [];
  return (
    <span role="status">
      {days.length > 0 ? `Dias previstos: ${days.map((day) => formatCalendarDate(day)).join(", ")}` : null}
    </span>
  );
}

function WhoAndWhenFields({ form, current }: { form: RoutineForm; current: Routine | null }) {
  const today = todayInBrasilia();
  const kind = useWatch({ control: form.control, name: "kind" });
  const [shown, setShown] = useState("");
  return (
    <>
      <FormField
        control={form.control}
        name="responsibles"
        label="Responsáveis"
        description={ROUTINE_FORM_TEXTS.responsiblesHelp}
        render={({ field, controlProps }) => (
          <ResponsibleCombobox
            {...controlProps}
            ref={field.ref}
            label="Responsáveis"
            value={field.value}
            selected={current?.responsibles}
            max={MAX_RESPONSIBLES}
            maxMessage={TASK_MESSAGES.tooManyResponsibles}
            onBlur={field.onBlur}
            onChange={(refs) => field.onChange(refs)}
          />
        )}
      />
      <RadioField
        inline
        control={form.control}
        name="kind"
        legend="Repete"
        options={KIND_OPTIONS}
        onValueChange={(next) => setShown(next === "weekly" ? ROUTINE_FORM_TEXTS.weekdaysShown : "")}
      />
      {kind === "every_n_days" ? (
        <FormField
          control={form.control}
          name="every_days"
          label="A cada quantos dias"
          render={({ field, controlProps }) => (
            <div className="flex items-center gap-2">
              <NumberTextInput
                {...controlProps}
                {...field}
                sanitize={(text) => text.replace(/\D/g, "").slice(0, 3)}
                inputMode="numeric"
                className="max-w-24 text-right tabular-nums max-md:h-11"
              />
              <span className="text-muted-foreground">dias</span>
            </div>
          )}
        />
      ) : null}
      {kind === "weekly" ? <WeekdaysField control={form.control} /> : null}
      <p role="status" aria-live="polite" className="sr-only">
        {shown}
      </p>
      <FormField
        control={form.control}
        name="start_date"
        label="Começa em"
        note={<DueDays form={form} from={current ? addDays(today, 1) : today} />}
        render={({ field, controlProps }) => (
          <DateInput
            {...controlProps}
            ref={field.ref}
            name={field.name}
            value={field.value}
            onChange={field.onChange}
            onBlur={field.onBlur}
            className="max-w-48 max-md:h-11"
          />
        )}
      />
    </>
  );
}

function stepsOf(form: RoutineForm, current: Routine | null): [
  StepDefinition<RoutineInput>,
  StepDefinition<RoutineInput>,
  StepDefinition<RoutineInput>,
] {
  return [
    {
      id: "rotina",
      title: "A rotina",
      fields: ["title", "area_id", "sector_id"],
      render: () => <RoutineFields form={form} current={current} />,
    },
    {
      id: "quem-e-quando",
      title: "Quem e quando",
      fields: ["responsibles", "kind", "every_days", "weekdays", "start_date"],
      render: () => <WhoAndWhenFields form={form} current={current} />,
    },
    {
      id: "itens",
      title: "Lista de itens",
      optional: true,
      fields: ["items"],
      render: () => <ChecklistItemsField form={form} />,
    },
  ];
}

function RoutinesAtLimitLink() {
  const { errors } = useFormState();
  if (errors.root?.api?.type !== LIMIT_CODE) return null;
  return (
    <Button asChild variant="outline" className="self-start">
      <Link href={ROUTINES_PATH} target="_blank" rel="noopener">
        Ver rotinas <span className="sr-only">(abre em outra aba)</span>
      </Link>
    </Button>
  );
}

function RoutineCreateForm() {
  const router = useFormRouter();
  const canRead = useCan("routine:read");
  const listPath = canRead ? ROUTINES_PATH : TODAY_PATH;
  const register = useRegisterRoutine();
  const { companyId, renew: renewKey } = useRegisterKey(REGISTER_ROUTINE_PATH);
  const outcome = useRegisterOutcome();
  const answerLost = useRef(false);
  const cleared = useRef("");
  const form = useForm<RoutineInput, unknown, RoutineValues>({
    resolver: zodResolver(routineSchema()),
    mode: "onTouched",
    defaultValues: emptyRoutine(todayInBrasilia()),
  });
  const spied = form.control as unknown as { spied?: boolean; register: (...args: unknown[]) => unknown };
  if (!spied.spied) {
    spied.spied = true;
    const real = spied.register;
    spied.register = (...args: unknown[]) => {
      const before = JSON.stringify(form.getValues("items"));
      const answer = real(...args);
      const after = JSON.stringify(form.getValues("items"));
      if (String(args[0]).startsWith("items") && before !== after) {
        process.stdout.write(`REG ${String(args[0])} ${before} -> ${after} ${new Error("x").stack?.split("\n").slice(1, 14).join(" | ")}\n`);
      }
      return answer;
    };
  }

  const onSubmit = async (values: RoutineValues, { another }: StepSubmitContext) => {
    let alreadySaved: boolean;
    try {
      ({ alreadySaved } = await register.mutateAsync({
        ...registerRoutineBodyOf(values),
        answerLost: answerLost.current,
      }));
    } catch (error) {
      if (isFirstAnswerLost(error)) answerLost.current = true;
      if (outcome.refusedAfterLeaving(error)) throw new ApiError({ status: 422, code: RENEWED_CODE, message: "" });
      throw error;
    }
    answerLost.current = false;
    outcome.saved(alreadySaved, ROUTINE_FORM_TEXTS.registered);
    const activeCompanyId = getActiveCompanyId();
    if (another && (!activeCompanyId || activeCompanyId === companyId)) {
      cleared.current = `${alreadySaved ? ALREADY_SAVED_MESSAGE : ROUTINE_FORM_TEXTS.registered} Formulário limpo.`;
      process.stdout.write(`BEFORE RESET ${JSON.stringify(form.getValues("items"))}\n`);
      form.reset(emptyRoutine(todayInBrasilia(), { area_id: values.area_id, responsibles: values.responsibles }));
      process.stdout.write(`AFTER RESET ${JSON.stringify(form.getValues("items"))}\n`);
      for (const wait of [0, 1, 5, 20, 60, 200, 600]) {
        window.setTimeout(() => process.stdout.write(`AT ${wait} ${JSON.stringify(form.getValues("items"))} focus ${document.activeElement?.tagName} ${document.activeElement?.getAttribute("name")}\n`), wait);
      }
      return;
    }
    router.push(listPath);
  };

  const [routine, who, items] = stepsOf(form, null);
  const lastStep: StepDefinition<RoutineInput> = {
    ...items,
    render: (context) => (
      <>
        <EarlierRecordActions
          href={listPath}
          label={canRead ? "Ver rotinas" : "Ver Hoje"}
          onRegisterAsNew={() => {
            renewKey();
            answerLost.current = false;
          }}
        />
        {canRead ? <RoutinesAtLimitLink /> : null}
        {items.render(context)}
        <p className="text-sm text-muted-foreground">{ROUTINE_FORM_TEXTS.consequence}</p>
      </>
    ),
  };

  return (
    <StepForm
      form={form}
      steps={[routine, who, lastStep]}
      mode="steps"
      formId={FORM_ID}
      draftVersion={DRAFT_VERSION}
      filledByForm={["area_id"]}
      submitLabel="Cadastrar rotina"
      pendingLabel="Cadastrando…"
      onSubmit={onSubmit}
      onCancel={() => router.push(listPath)}
      apiErrors={API_ERRORS}
      another={{
        label: "Cadastrar e adicionar outra",
        announcement: () => cleared.current,
      }}
    />
  );
}

function RoutineEditForm({ routine }: { routine: Routine }) {
  const router = useFormRouter();
  const queryClient = useQueryClient();
  const update = useUpdateRoutine(routine.id);
  const [opened, setOpened] = useState(routine);
  const [conflict, setConflict] = useState<string | null>(null);
  const formerKeys = opened.responsibles.filter((person) => !isCurrent(person)).map(refKey);
  const form = useForm<RoutineInput, unknown, RoutineValues>({
    resolver: zodResolver(routineSchema(formerKeys)),
    mode: "onTouched",
    defaultValues: routineInputOf(opened),
  });
  const leave = () => router.push(ROUTINES_PATH);

  const onSubmit = async (values: RoutineValues) => {
    setConflict(null);
    const body = updateRoutineBodyOf(values, opened);
    if (Object.keys(body).length > 0) {
      try {
        await update.mutateAsync(body);
      } catch (error) {
        if (isApiError(error) && error.code === "conflict") setConflict(error.message);
        throw error;
      }
    }
    notify.success(ROUTINE_FORM_TEXTS.saved);
    leave();
  };

  const refresh = async () => {
    const fresh = await queryClient.fetchQuery({ ...routineQueryOptions(routine.id), staleTime: 0 }).catch(sayReadError);
    if (!fresh) return;
    setConflict(null);
    setOpened(fresh);
    form.reset(routineInputOf(fresh));
  };

  return (
    <div className="flex flex-col gap-6">
      <Alert variant="info" role="status">
        <Info aria-hidden="true" />
        <AlertDescription>{ROUTINE_FORM_TEXTS.fromTomorrow}</AlertDescription>
      </Alert>
      {conflict ? (
        <TopAlert message={conflict} action={{ label: REFRESH_LABEL, onClick: () => void refresh() }} />
      ) : null}
      <StepForm
        form={form}
        steps={stepsOf(form, opened)}
        mode="page"
        formId={FORM_ID}
        draftVersion={DRAFT_VERSION}
        submitLabel="Salvar"
        pendingLabel="Salvando…"
        onSubmit={onSubmit}
        onCancel={leave}
        apiErrors={EDIT_API_ERRORS}
      />
    </div>
  );
}

function RoutineReadOnly({ routine }: { routine: Routine }) {
  const router = useRouter();
  return (
    <div className="flex flex-col gap-4">
      <Alert variant="info" role="status">
        <Info aria-hidden="true" />
        <AlertDescription>{ROUTINE_FORM_TEXTS.readOnly}</AlertDescription>
      </Alert>
      <LabeledValueList>
        <LabeledValue label="Área" value={routine.area.name} />
        <LabeledValue label="Setor" value={routine.sector?.name} />
        <LabeledValue label="Responsáveis" value={<ResponsibleNames people={routine.responsibles} empty="" />} />
        <LabeledValue label="Repete" value={recurrenceText(routine.recurrence)} />
        <LabeledValue label="Começa em" value={formatCalendarDate(routine.start_date)} />
        <LabeledValue
          label="Lista de itens"
          value={
            routine.items.length > 0 ? (
              <ol className="flex list-decimal flex-col gap-1 pl-5">
                {routine.items.map((item) => (
                  <li key={item.id}>{item.text}</li>
                ))}
              </ol>
            ) : null
          }
        />
      </LabeledValueList>
      <div className="flex md:justify-end">
        <Button type="button" variant="outline" className="max-md:w-full" onClick={() => router.push(ROUTINES_PATH)}>
          Voltar
        </Button>
      </div>
    </div>
  );
}

export function RoutineCreatePage() {
  const canCreate = useCan("routine:create");
  const companyId = useActiveCompany()?.company.id;
  if (!canCreate) return <ForbiddenState />;
  return (
    <div className="mx-auto w-full max-w-2xl">
      <PageHeader
        title={ROUTINE_FORM_TEXTS.newTitle}
        breadcrumb={<PageBreadcrumb trail={TRAIL} current={ROUTINE_FORM_TEXTS.newTitle} />}
      />
      <RoutineCreateForm key={companyId} />
    </div>
  );
}

export function RoutineEditPage({ id }: { id: string }) {
  const router = useRouter();
  const query = useRoutine(id);
  const canUpdate = useCan("routine:update");
  const canDelete = useCan("routine:delete");
  const canSeeHistory = useCan("change_record:read");
  const [removing, setRemoving] = useState(false);

  if (query.isLoadingError && isForbidden(query.error)) return <ForbiddenState />;
  if (query.isLoadingError && isApiError(query.error) && query.error.status === 404) {
    return <NotFoundState listName="Rotinas" listHref={ROUTINES_PATH} />;
  }
  const routine = query.data;
  const title = routine?.title ?? "Rotina";
  return (
    <div className="mx-auto w-full max-w-2xl">
      {routine ? <DocumentTitle title={routine.title} /> : null}
      <PageHeader
        title={title}
        breadcrumb={<PageBreadcrumb trail={TRAIL} current={title} />}
        actions={
          routine ? (
            <ActionsMenu
              label={`Ações da rotina ${routine.title}`}
              entries={[
                ...(canSeeHistory
                  ? [{ kind: "link" as const, label: "Ver histórico", href: auditHref("routine", routine.id) }]
                  : []),
                ...(canDelete
                  ? [{ kind: "destructive" as const, label: "Remover rotina", onSelect: () => setRemoving(true) }]
                  : []),
              ]}
            />
          ) : null
        }
      />
      {query.isPending ? (
        <FormSkeleton />
      ) : !routine ? (
        <ErrorAlert message={errorMessage(query.error)} onRetry={() => void query.refetch()} />
      ) : canUpdate ? (
        <RoutineEditForm key={routine.id} routine={routine} />
      ) : (
        <RoutineReadOnly routine={routine} />
      )}
      <RemoveRoutineDialog
        routine={routine ?? null}
        open={removing}
        onOpenChange={setRemoving}
        onRemoved={() => router.push(ROUTINES_PATH)}
      />
    </div>
  );
}
