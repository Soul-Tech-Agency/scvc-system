"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useQueryClient } from "@tanstack/react-query";
import { ChevronDown, CircleAlert, Info } from "lucide-react";
import Link from "next/link";
import { useEffect, useRef, useState } from "react";
import { flushSync } from "react-dom";
import { useForm, useFormState, useWatch, type UseFormReturn } from "react-hook-form";

import { DateInput } from "@/components/shared/date-input";
import { DocumentTitle } from "@/components/shared/document-title";
import { EarlierRecordActions } from "@/components/shared/earlier-record-actions";
import { ErrorAlert } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { FormField } from "@/components/shared/form-field";
import { LabeledValue, LabeledValueList } from "@/components/shared/labeled-value";
import { MemberCombobox, type MemberChoice } from "@/components/shared/member-combobox";
import { NotFoundState } from "@/components/shared/not-found-state";
import { PageBreadcrumb } from "@/components/shared/page-breadcrumb";
import { PageHeader } from "@/components/shared/page-header";
import { StepForm, type StepDefinition, type StepSubmitContext } from "@/components/shared/step-form";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Collapsible, CollapsibleContent, CollapsibleTrigger } from "@/components/ui/collapsible";
import { Input } from "@/components/ui/input";
import { Skeleton } from "@/components/ui/skeleton";
import { Textarea } from "@/components/ui/textarea";
import { useActiveCompany, useCan, useIsOwner } from "@/lib/account/active-company-context";
import { useMe } from "@/lib/account/queries";
import { ApiError, errorMessage, isApiError } from "@/lib/api/api-error";
import {
  ALREADY_SAVED_MESSAGE,
  REGISTER_KEY_ERRORS,
  RENEWED_CODE,
  isEarlierRecordError,
  isFirstAnswerLost,
  useRegisterKey,
} from "@/lib/api/register-key";
import { getActiveCompanyId } from "@/lib/active-company";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { notify } from "@/lib/notify";
import { todayInBrasilia } from "@/lib/period";
import { memberNameKeys } from "@/lib/records/member-names";
import { useFormRouter } from "@/lib/use-form-router";
import { useRegisterOutcome } from "@/lib/use-register-outcome";
import { isCalendarDate } from "@/lib/validators";

import { fetchAreas, fetchSectors, AREAS_PAGE_SIZE, SECTORS_PAGE_SIZE, useAreas } from "../api/areas";
import { areaKeys, sectorKeys } from "../api/keys";
import { isCurrent, refKey, type Responsible } from "../api/people";
import { REGISTER_TASK_PATH, taskQueryOptions, useRegisterTask, useTask, useUpdateTask, type Person, type Task } from "../api/tasks";
import { AREAS_PATH, MY_TASKS_PATH, TASKS_PATH, TEXT_MAX, editTaskHref, taskHref } from "../lib/labels";
import {
  MAX_RESPONSIBLES,
  PRIORITIES,
  TASK_MESSAGES,
  emptyTask,
  registerBodyOf,
  taskInputOf,
  taskSchema,
  updateBodyOf,
  type TaskInput,
  type TaskValues,
} from "../schemas/task-schema";
import { AreaSelect, SectorSelect } from "./area-select";
import { RadioField } from "@/components/shared/radio-field";
import { ResponsibleCombobox } from "./responsible-combobox";
import { TaskStatusBadge } from "./task-badges";

export const TASK_FORM_TEXTS = {
  newTitle: "Nova tarefa",
  editTitle: "Editar tarefa",
  stepTask: "A tarefa",
  stepWho: "Quem e quando",
  title: "Tarefa",
  area: "Área",
  sector: "Setor",
  sectorFirst: "Escolha a área primeiro.",
  sectorCleared: "O setor foi limpo.",
  description: "Descrição",
  responsibles: "Responsáveis",
  responsiblesHelp: "Quem tem acesso vê a tarefa em Minhas tarefas. Quem está sem acesso não recebe aviso: combine com a pessoa.",
  nobodyHasAccess:
    "Ninguém escolhido tem acesso ao sistema. A situação desta tarefa só muda pelo dono ou por quem pode alterar tarefas.",
  deadline: "Prazo",
  pastDeadline: "Esta data já passou. A tarefa será registrada como atrasada.",
  priority: "Prioridade",
  requester: "Quem pediu",
  requesterPlaceholder: "Escolha quem pediu",
  notes: "Anotações",
  consequence: "A tarefa recebe o próximo número e aparece em Minhas tarefas dos responsáveis com acesso.",
  noAreas: "A companhia ainda não tem áreas. Cadastre as áreas para registrar tarefas.",
  registerAreas: "Cadastrar áreas",
  askOwner: "Peça a um dono para cadastrar as áreas.",
  refreshLists: "Atualizar listas",
  register: "Registrar tarefa",
  registering: "Registrando…",
  another: "Registrar e adicionar outra",
  registered: "Tarefa registrada.",
  save: "Salvar",
  saving: "Salvando…",
  saved: "Alterações salvas.",
  statusHelp: "Para iniciar, concluir, cancelar ou reabrir, use os botões da tarefa.",
  backToTask: "Voltar para a tarefa",
  origin: "Aberta por uma observação da vistoria",
  refresh: "Atualizar",
};

const PRIORITY_OPTIONS = [
  { value: "high", label: "Alta" },
  { value: "medium", label: "Média" },
  { value: "low", label: "Baixa" },
] as const satisfies readonly { value: (typeof PRIORITIES)[number]; label: string }[];

const FORM_ID = "tarefa";
const DRAFT_VERSION = 1;
const TRAIL = [{ label: "Tarefas", href: TASKS_PATH }] as const;

const API_ERRORS: ApiErrorOptions<TaskInput> = {
  codes: { not_found: "none", forbidden: "none", conflict: "toast", ...REGISTER_KEY_ERRORS },
};

const EDIT_API_ERRORS: ApiErrorOptions<TaskInput> = {
  codes: { not_found: "none", forbidden: "none", conflict: "none" },
};

type TaskForm = UseFormReturn<TaskInput, unknown, TaskValues>;
type Names = { responsibles: Responsible[]; requester: MemberChoice | null };

function choiceOf(person: Person): MemberChoice {
  return { user_id: person.user_id, name: person.name ?? "", former: !person.member };
}

function TopAlert({ message, action }: { message: string; action?: { label: string; onClick: () => void } }) {
  return (
    <Alert variant="destructive" role="alert">
      <CircleAlert aria-hidden="true" />
      <AlertDescription className="flex flex-col items-start gap-3">
        <p>{message}</p>
        {action ? (
          <Button type="button" variant="outline" className="text-foreground" onClick={action.onClick}>
            {action.label}
          </Button>
        ) : null}
      </AlertDescription>
    </Alert>
  );
}

function NoAreas() {
  const canCreate = useCan("sector:create");
  const owner = useIsOwner();
  return (
    <Alert variant="info" role="status">
      <Info aria-hidden="true" />
      <AlertDescription className="flex flex-col items-start gap-3">
        <p>{TASK_FORM_TEXTS.noAreas}</p>
        {canCreate || owner ? (
          <Button asChild variant="outline" className="text-foreground">
            <Link href={AREAS_PATH}>{TASK_FORM_TEXTS.registerAreas}</Link>
          </Button>
        ) : (
          <p>{TASK_FORM_TEXTS.askOwner}</p>
        )}
      </AlertDescription>
    </Alert>
  );
}

function TaskStepFields({ form, current }: { form: TaskForm; current: Task | null }) {
  const areas = useAreas();
  const [cleared, setCleared] = useState("");
  const areaId = useWatch({ control: form.control, name: "area_id" });
  const noAreas = areas.data !== undefined && areas.data.data.length === 0 && current === null;

  return (
    <>
      <FormField
        control={form.control}
        name="title"
        label={TASK_FORM_TEXTS.title}
        render={({ field, controlProps }) => (
          <Input {...controlProps} {...field} maxLength={TEXT_MAX} autoComplete="off" enterKeyHint="next" className="max-md:h-11" />
        )}
      />
      <div className="grid gap-4 md:grid-cols-2">
        {noAreas ? (
          <NoAreas />
        ) : (
          <FormField
            control={form.control}
            name="area_id"
            label={TASK_FORM_TEXTS.area}
            render={({ field, controlProps }) => (
              <AreaSelect
                {...controlProps}
                ref={field.ref}
                value={field.value}
                current={current?.area ?? null}
                onBlur={field.onBlur}
                onChange={(next) => {
                  field.onChange(next);
                  if (next !== field.value && form.getValues("sector_id") !== null) {
                    form.setValue("sector_id", null, { shouldDirty: true });
                    setCleared(TASK_FORM_TEXTS.sectorCleared);
                  }
                }}
              />
            )}
          />
        )}
        <FormField
          control={form.control}
          name="sector_id"
          label={TASK_FORM_TEXTS.sector}
          optional
          description={areaId ? undefined : TASK_FORM_TEXTS.sectorFirst}
          render={({ field, controlProps }) => (
            <SectorSelect
              {...controlProps}
              ref={field.ref}
              areaId={areaId}
              value={field.value}
              current={current?.sector ?? null}
              onBlur={field.onBlur}
              onChange={(next) => {
                setCleared("");
                field.onChange(next);
              }}
            />
          )}
        />
      </div>
      <p role="status" aria-live="polite" className="sr-only">
        {cleared}
      </p>
      <FormField
        control={form.control}
        name="description"
        label={TASK_FORM_TEXTS.description}
        optional
        render={({ field, controlProps }) => <Textarea {...controlProps} {...field} rows={3} />}
      />
    </>
  );
}

function NotesField({ form }: { form: TaskForm }) {
  const [opened, setOpened] = useState(false);
  const notes = useWatch({ control: form.control, name: "notes" });
  const { errors } = useFormState({ control: form.control, name: "notes" });
  const open = opened || notes !== "" || Boolean(errors.notes);
  return (
    <Collapsible open={open} onOpenChange={setOpened}>
      <CollapsibleTrigger asChild>
        <Button type="button" variant="ghost" className="-ml-3 max-md:h-11" aria-expanded={open}>
          <ChevronDown aria-hidden="true" className={open ? "rotate-180" : undefined} />
          {`${TASK_FORM_TEXTS.notes} (opcional)`}
        </Button>
      </CollapsibleTrigger>
      <CollapsibleContent className="pt-2">
        <FormField
          control={form.control}
          name="notes"
          label={TASK_FORM_TEXTS.notes}
          optional
          render={({ field, controlProps }) => <Textarea {...controlProps} {...field} rows={3} />}
        />
      </CollapsibleContent>
    </Collapsible>
  );
}

function WhoStepFields({
  form,
  names,
  onNames,
  consequence,
}: {
  form: TaskForm;
  names: Names;
  onNames: (names: Names) => void;
  consequence: boolean;
}) {
  const today = todayInBrasilia();
  return (
    <>
      <FormField
        control={form.control}
        name="responsibles"
        label={TASK_FORM_TEXTS.responsibles}
        description={TASK_FORM_TEXTS.responsiblesHelp}
        note={<NobodyHasAccessNote people={names.responsibles} />}
        render={({ field, controlProps }) => (
          <ResponsibleCombobox
            {...controlProps}
            ref={field.ref}
            label={TASK_FORM_TEXTS.responsibles}
            value={field.value}
            selected={names.responsibles}
            max={MAX_RESPONSIBLES}
            maxMessage={TASK_MESSAGES.tooManyResponsibles}
            onBlur={field.onBlur}
            onChange={(refs, people) => {
              field.onChange(refs);
              onNames({ ...names, responsibles: people });
            }}
          />
        )}
      />
      <FormField
        control={form.control}
        name="deadline"
        label={TASK_FORM_TEXTS.deadline}
        optional
        note={
          <DeadlineNote form={form} today={today} />
        }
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
      <RadioField inline control={form.control} name="priority" legend={TASK_FORM_TEXTS.priority} options={PRIORITY_OPTIONS} />
      <FormField
        control={form.control}
        name="requester_id"
        label={TASK_FORM_TEXTS.requester}
        render={({ field, controlProps }) => (
          <MemberCombobox
            {...controlProps}
            ref={field.ref}
            label={TASK_FORM_TEXTS.requester}
            placeholder={TASK_FORM_TEXTS.requesterPlaceholder}
            value={field.value}
            selected={names.requester}
            onBlur={field.onBlur}
            onChange={(id, member) => {
              field.onChange(id);
              onNames({ ...names, requester: member });
            }}
          />
        )}
      />
      <NotesField form={form} />
      {consequence ? <p className="text-sm text-muted-foreground">{TASK_FORM_TEXTS.consequence}</p> : null}
    </>
  );
}

function NobodyHasAccessNote({ people }: { people: readonly Responsible[] }) {
  if (people.length === 0 || people.some((person) => person.access)) return null;
  return (
    <span role="status" className="flex items-start gap-2">
      <Info aria-hidden="true" className="mt-0.5 size-4 shrink-0" />
      <span>{TASK_FORM_TEXTS.nobodyHasAccess}</span>
    </span>
  );
}

function DeadlineNote({ form, today }: { form: TaskForm; today: string }) {
  const deadline = useWatch({ control: form.control, name: "deadline" });
  if (!isCalendarDate(deadline) || deadline >= today) return null;
  return <span className="text-sm text-muted-foreground">{TASK_FORM_TEXTS.pastDeadline}</span>;
}

function useRefreshLists(form: TaskForm) {
  const queryClient = useQueryClient();
  return async () => {
    void queryClient.invalidateQueries({ queryKey: memberNameKeys.all });
    const areaId = form.getValues("area_id");
    const sectorId = form.getValues("sector_id");
    const [areas, sectors] = await Promise.all([
      queryClient.fetchQuery({
        queryKey: areaKeys.list({ per_page: AREAS_PAGE_SIZE }),
        queryFn: ({ signal }) => fetchAreas({ per_page: AREAS_PAGE_SIZE }, signal),
        staleTime: 0,
      }),
      areaId
        ? queryClient.fetchQuery({
            queryKey: sectorKeys.list({ per_page: SECTORS_PAGE_SIZE, area_id: areaId }),
            queryFn: ({ signal }) => fetchSectors({ per_page: SECTORS_PAGE_SIZE, area_id: areaId }, signal),
            staleTime: 0,
          })
        : null,
    ]);
    if (areaId && !areas.data.some((area) => area.id === areaId)) form.setValue("area_id", null);
    if (sectorId && (!sectors || !sectors.data.some((sector) => sector.id === sectorId))) form.setValue("sector_id", null);
  };
}

function TaskCreateForm({ me }: { me: { id: string; name: string } }) {
  const router = useFormRouter();
  const canRead = useCan("task:read");
  const listPath = canRead ? TASKS_PATH : MY_TASKS_PATH;
  const register = useRegisterTask();
  const { companyId, renew: renewKey } = useRegisterKey(REGISTER_TASK_PATH);
  const outcome = useRegisterOutcome();
  const answerLost = useRef(false);
  const [repeatAnother, setRepeatAnother] = useState(false);
  const wantedAnother = useRef(false);
  const cleared = useRef("");
  const areas = useAreas();
  const [top, setTop] = useState<{ message: string; missing: boolean } | null>(null);
  const [names, setNames] = useState<Names>({ responsibles: [], requester: { user_id: me.id, name: me.name } });
  const form = useForm<TaskInput, unknown, TaskValues>({
    resolver: zodResolver(taskSchema()),
    mode: "onTouched",
    defaultValues: emptyTask(me.id),
  });
  const refreshLists = useRefreshLists(form);
  const onlyArea = areas.data?.data.length === 1 ? areas.data.data[0] : undefined;

  useEffect(() => {
    if (onlyArea && form.getValues("area_id") === null) form.setValue("area_id", onlyArea.id);
  }, [onlyArea, form]);

  const onSubmit = async (values: TaskValues, context: StepSubmitContext) => {
    setTop(null);
    let task: Task;
    let alreadySaved: boolean;
    try {
      ({ task, alreadySaved } = await register.mutateAsync({ ...registerBodyOf(values), answerLost: answerLost.current }));
    } catch (error) {
      if (isFirstAnswerLost(error)) answerLost.current = true;
      if (isApiError(error) && isEarlierRecordError(error.code)) wantedAnother.current = context.another || repeatAnother;
      if (isApiError(error) && error.status === 404 && !error.field) setTop({ message: error.message, missing: true });
      if (isApiError(error) && error.status === 403) setTop({ message: error.message, missing: false });
      if (outcome.refusedAfterLeaving(error)) throw new ApiError({ status: 422, code: RENEWED_CODE, message: "" });
      throw error;
    }
    answerLost.current = false;
    outcome.saved(alreadySaved, TASK_FORM_TEXTS.registered);
    const activeCompanyId = getActiveCompanyId();
    if (activeCompanyId && activeCompanyId !== companyId) {
      router.push(listPath);
      return;
    }
    if (context.another || repeatAnother) {
      cleared.current = `${alreadySaved ? ALREADY_SAVED_MESSAGE : TASK_FORM_TEXTS.registered} Formulário limpo.`;
      form.reset(emptyTask(values.requester_id, values.area_id));
      setNames({ responsibles: [], requester: names.requester });
      return;
    }
    const mine = task.caller_is_responsible;
    router.push(canRead || mine ? taskHref(task.id) : MY_TASKS_PATH);
  };

  const steps: StepDefinition<TaskInput>[] = [
    {
      id: "tarefa",
      title: TASK_FORM_TEXTS.stepTask,
      fields: ["title", "area_id", "sector_id", "description"],
      render: () => <TaskStepFields form={form} current={null} />,
    },
    {
      id: "quem-e-quando",
      title: TASK_FORM_TEXTS.stepWho,
      fields: ["responsibles", "deadline", "priority", "requester_id", "notes"],
      render: () => (
        <>
          {top ? (
            <TopAlert
              message={top.message}
              action={
                top.missing
                  ? {
                      label: TASK_FORM_TEXTS.refreshLists,
                      onClick: () => {
                        setTop(null);
                        void refreshLists();
                      },
                    }
                  : undefined
              }
            />
          ) : null}
          <EarlierRecordActions
            href={listPath}
            label={canRead ? "Ver tarefas" : "Ver minhas tarefas"}
            onRegisterAsNew={() => {
              renewKey();
              answerLost.current = false;
              flushSync(() => setRepeatAnother(wantedAnother.current));
              queueMicrotask(() => setRepeatAnother(false));
            }}
          />
          <WhoStepFields form={form} names={names} onNames={setNames} consequence />
        </>
      ),
    },
  ];

  return (
    <StepForm
      form={form}
      steps={steps}
      mode="steps"
      formId={FORM_ID}
      draftVersion={DRAFT_VERSION}
      filledByForm={["area_id"]}
      submitLabel={TASK_FORM_TEXTS.register}
      pendingLabel={TASK_FORM_TEXTS.registering}
      onSubmit={onSubmit}
      onCancel={() => router.push(listPath)}
      apiErrors={API_ERRORS}
      another={{
        label: TASK_FORM_TEXTS.another,
        pendingLabel: TASK_FORM_TEXTS.registering,
        announcement: () => cleared.current,
      }}
      restartOnSave={repeatAnother ? { announcement: () => cleared.current } : undefined}
    />
  );
}

function namesOf(task: Task): Names {
  return { responsibles: task.responsibles, requester: choiceOf(task.requester) };
}

function TaskEditForm({ task }: { task: Task }) {
  const router = useFormRouter();
  const queryClient = useQueryClient();
  const update = useUpdateTask(task.id);
  const formerKeys = task.responsibles.filter((person) => !isCurrent(person)).map(refKey);
  const [top, setTop] = useState<{ message: string; refresh: boolean } | null>(null);
  const [names, setNames] = useState<Names>(() => namesOf(task));
  const form = useForm<TaskInput, unknown, TaskValues>({
    resolver: zodResolver(taskSchema(formerKeys)),
    mode: "onTouched",
    defaultValues: taskInputOf(task),
  });
  const leave = () => router.push(taskHref(task.id));

  const onSubmit = async (values: TaskValues) => {
    setTop(null);
    const body = updateBodyOf(values, task);
    if (Object.keys(body).length > 0) {
      try {
        await update.mutateAsync(body);
      } catch (error) {
        if (isApiError(error) && error.code === "conflict") setTop({ message: error.message, refresh: true });
        else if (isApiError(error) && (error.status === 403 || (error.status === 404 && !error.field))) {
          setTop({ message: error.message, refresh: false });
        }
        throw error;
      }
    }
    notify.success(TASK_FORM_TEXTS.saved);
    leave();
  };

  const refresh = async () => {
    setTop(null);
    const fresh = await queryClient.fetchQuery({ ...taskQueryOptions(task.id), staleTime: 0 });
    form.reset(taskInputOf(fresh));
    setNames(namesOf(fresh));
  };

  const steps: StepDefinition<TaskInput>[] = [
    {
      id: "tarefa",
      title: TASK_FORM_TEXTS.stepTask,
      fields: ["title", "area_id", "sector_id", "description"],
      render: () => <TaskStepFields form={form} current={task} />,
    },
    {
      id: "quem-e-quando",
      title: TASK_FORM_TEXTS.stepWho,
      fields: ["responsibles", "deadline", "priority", "requester_id", "notes"],
      render: () => <WhoStepFields form={form} names={names} onNames={setNames} consequence={false} />,
    },
  ];

  return (
    <div className="flex flex-col gap-6">
      <LabeledValueList>
        <LabeledValue label="Número" value={`nº ${task.number}`} />
        <LabeledValue
          label="Status"
          value={
            <span className="flex flex-col items-start gap-1">
              <TaskStatusBadge status={task.status} />
              <span className="text-sm text-muted-foreground">{TASK_FORM_TEXTS.statusHelp}</span>
            </span>
          }
          action={
            <Button asChild variant="link" className="px-0">
              <Link href={taskHref(task.id)}>{TASK_FORM_TEXTS.backToTask}</Link>
            </Button>
          }
        />
        {task.origin.kind === "observation" ? <LabeledValue label="Origem" value={TASK_FORM_TEXTS.origin} /> : null}
      </LabeledValueList>
      {top ? (
        <TopAlert
          message={top.message}
          action={top.refresh ? { label: TASK_FORM_TEXTS.refresh, onClick: () => void refresh() } : undefined}
        />
      ) : null}
      <StepForm
        form={form}
        steps={steps}
        mode="page"
        formId={FORM_ID}
        draftVersion={DRAFT_VERSION}
        submitLabel={TASK_FORM_TEXTS.save}
        pendingLabel={TASK_FORM_TEXTS.saving}
        onSubmit={(values) => onSubmit(values)}
        onCancel={leave}
        apiErrors={EDIT_API_ERRORS}
      />
    </div>
  );
}

function FormSkeleton() {
  return (
    <div role="status" aria-busy="true" className="flex flex-col gap-4">
      <span className="sr-only">Carregando…</span>
      <Skeleton className="h-6 w-40" />
      <Skeleton className="h-10" />
      <Skeleton className="h-10" />
      <Skeleton className="h-20" />
      <Skeleton className="h-6 w-40" />
      <Skeleton className="h-10" />
    </div>
  );
}

export function TaskCreatePage() {
  const canCreate = useCan("task:create");
  const companyId = useActiveCompany()?.company.id;
  const me = useMe();
  if (!canCreate) return <ForbiddenState />;
  return (
    <div className="mx-auto w-full max-w-2xl">
      <PageHeader title={TASK_FORM_TEXTS.newTitle} breadcrumb={<PageBreadcrumb trail={TRAIL} current={TASK_FORM_TEXTS.newTitle} />} />
      {me.data ? (
        <TaskCreateForm key={companyId} me={{ id: me.data.id, name: me.data.name ?? "" }} />
      ) : me.isError ? (
        <ErrorAlert message={errorMessage(me.error)} onRetry={() => void me.refetch()} />
      ) : (
        <FormSkeleton />
      )}
    </div>
  );
}

function TaskEdit({ id }: { id: string }) {
  const task = useTask(id);
  const header = (
    <PageHeader
      title={TASK_FORM_TEXTS.editTitle}
      breadcrumb={
        <PageBreadcrumb
          trail={[...TRAIL, { label: task.data ? `Tarefa nº ${task.data.number}` : "Tarefa", href: taskHref(id) }]}
          current={TASK_FORM_TEXTS.editTitle}
        />
      }
    />
  );
  if (isApiError(task.error) && task.error.status === 403) return <ForbiddenState />;
  if (isApiError(task.error) && task.error.status === 404) return <NotFoundState listName="as tarefas" listHref={TASKS_PATH} />;
  return (
    <div className="mx-auto w-full max-w-2xl">
      {task.data ? <DocumentTitle title={`Editar ${task.data.title}`} /> : null}
      {header}
      {task.isPending ? (
        <FormSkeleton />
      ) : task.data ? (
        <TaskEditForm key={editTaskHref(id)} task={task.data} />
      ) : (
        <ErrorAlert message={errorMessage(task.error)} onRetry={() => void task.refetch()} />
      )}
    </div>
  );
}

export function TaskEditPage({ id }: { id: string }) {
  const canUpdate = useCan("task:update");
  return canUpdate ? <TaskEdit id={id} /> : <ForbiddenState />;
}
