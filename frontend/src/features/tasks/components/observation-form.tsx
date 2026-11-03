"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { Check, CheckCheck, CheckCircle2, ChevronRight, CircleAlert, OctagonAlert, TriangleAlert, type LucideIcon } from "lucide-react";
import { useRouter } from "next/navigation";
import { parseAsString, parseAsStringLiteral, useQueryStates } from "nuqs";
import { useEffect, useId, useRef, useState, type ReactNode } from "react";
import { Controller, useForm, useWatch, type UseFormReturn } from "react-hook-form";

import { DateInput } from "@/components/shared/date-input";
import { ErrorAlert } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { FieldErrorMessage, FormField } from "@/components/shared/form-field";
import { LabeledValue, LabeledValueList } from "@/components/shared/labeled-value";
import { MemberCombobox, type MemberChoice } from "@/components/shared/member-combobox";
import { NotFoundState } from "@/components/shared/not-found-state";
import { PageHeader } from "@/components/shared/page-header";
import { StepForm, type StepDefinition } from "@/components/shared/step-form";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Collapsible, CollapsibleContent, CollapsibleTrigger } from "@/components/ui/collapsible";
import { FieldDescription, FieldLegend, FieldSet } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { RadioGroup, RadioGroupItem } from "@/components/ui/radio-group";
import { Skeleton } from "@/components/ui/skeleton";
import { Textarea } from "@/components/ui/textarea";
import { useCan } from "@/lib/account/active-company-context";
import { useMe } from "@/lib/account/queries";
import { isApiError } from "@/lib/api/api-error";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { formatCalendarDate } from "@/lib/formatters";
import { notify } from "@/lib/notify";
import { todayInBrasilia } from "@/lib/period";
import { cn } from "@/lib/utils";
import { isCalendarDate } from "@/lib/validators";

import { fetchSector, useSectors, type Sector } from "../api/areas";
import { sectorKeys, tasksKeys } from "../api/keys";
import {
  useObservation,
  useRegisterObservation,
  useUpdateObservation,
  type Observation,
  type ObservationSituation,
  type RegisterObservationBody,
  type UpdateObservationBody,
} from "../api/observations";
import { taskQueryOptions, type Task } from "../api/tasks";
import {
  OBSERVATIONS_PATH,
  OBSERVATION_SITUATION_LABELS,
  PRIORITY_LABELS,
  observationHref,
  personName,
  taskHref,
} from "../lib/labels";
import {
  MAX_RESPONSIBLES,
  SUGGESTED_PRIORITY,
  actionBody,
  isFinding,
  observationSchema,
  opensTask,
  type ObservationFormInput,
} from "../schemas/observation-schema";
import { RadioField } from "@/components/shared/radio-field";
import { SectorCombobox, sectorLine } from "./sector-combobox";
import { TaskSituationBadge, TaskStatusBadge } from "./task-badges";
import { TextLink } from "@/components/shared/text-link";

export const INSPECTION_RETURN_PATH = "/tarefas/vistoria";
export const NEW_TITLE = "Nova observação";
export const EDIT_TITLE = "Editar observação";
export const INSPECTION_LINE = "Na vistoria de hoje";
export const SEVERE_REASON = "Uma observação grave sempre abre uma tarefa.";
export const CARETAKERS_HELP = "Quem cuida do setor vem marcado.";
export const SUGGESTED_HELP = "Sugerida pela situação.";
export const PAST_DEADLINE = "Esta data já passou. A tarefa nasce atrasada.";
export const OPENED_TASK_NOTE = "Mudar a situação da observação não muda a tarefa.";
export const REFRESH_LISTS = "Atualizar listas";
export const SAVED_TOAST = "Observação registrada.";
export const EDITED_TOAST = "Alterações salvas.";

export const SITUATION_HELP: Record<ObservationSituation, string> = {
  ok: "OK: o que está bom.",
  done: "Feito: algo que foi feito, não um problema.",
  minor: "Leve: arrumar, capinar.",
  moderate: "Média: sujeira acumulada, quebra, goteira.",
  severe: "Grave: risco de acidente, perda de grão, máquina parada.",
};

const SITUATIONS: readonly { value: ObservationSituation; icon: LucideIcon; span: string }[] = [
  { value: "ok", icon: CheckCircle2, span: "col-span-3 md:col-span-1" },
  { value: "done", icon: CheckCheck, span: "col-span-3 md:col-span-1" },
  { value: "minor", icon: CircleAlert, span: "col-span-2 md:col-span-1" },
  { value: "moderate", icon: TriangleAlert, span: "col-span-2 md:col-span-1" },
  { value: "severe", icon: OctagonAlert, span: "col-span-2 md:col-span-1" },
];

const PRIORITY_OPTIONS = (["high", "medium", "low"] as const).map((value) => ({ value, label: PRIORITY_LABELS[value] }));

const SITUATION_VALUES = ["ok", "done", "minor", "moderate", "severe"] as const;

const API_ERRORS: ApiErrorOptions<ObservationFormInput> = {
  fields: { action: "openTask" },
  codes: { not_found: "none", forbidden: "none" },
};

type Form = UseFormReturn<ObservationFormInput>;
type TopAlert = { message: string; refresh: boolean };

export function savedToast(observation: Observation): string {
  return observation.opened_task ? `${SAVED_TOAST} Tarefa nº ${observation.opened_task.number} aberta.` : SAVED_TOAST;
}

export function consequenceText(names: readonly string[]): string {
  const list = names.length <= 1 ? (names[0] ?? "") : `${names.slice(0, -1).join(", ")} e ${names.at(-1) ?? ""}`;
  return `Ao registrar, abrimos uma tarefa para ${list} e ela aparece em Minhas tarefas deles.`;
}

function memberCaretakers(sector: Sector): MemberChoice[] {
  return sector.caretakers
    .filter((person) => person.member)
    .map((person) => ({ user_id: person.user_id, name: person.name ?? personName(person) }));
}

function SituationField({ form, onChange }: { form: Form; onChange: (value: ObservationSituation) => void }) {
  const id = useId();
  const errorId = `${id}-error`;
  const helpId = `${id}-help`;
  return (
    <Controller
      control={form.control}
      name="situation"
      render={({ field, fieldState }) => {
        const message = fieldState.error?.message;
        const help = field.value === "" ? null : SITUATION_HELP[field.value];
        const describedBy = [message ? errorId : null, help ? helpId : null].filter(Boolean).join(" ") || undefined;
        return (
          <FieldSet data-invalid={message ? true : undefined} className="gap-0">
            <FieldLegend variant="label">Situação</FieldLegend>
            <RadioGroup
              ref={field.ref}
              name={field.name}
              value={field.value}
              aria-describedby={describedBy}
              onValueChange={(value) => {
                const next = SITUATION_VALUES.find((item) => item === value);
                if (!next) return;
                field.onChange(next);
                field.onBlur();
                onChange(next);
              }}
              className="grid grid-cols-6 gap-2 md:grid-cols-5"
            >
              {SITUATIONS.map((option) => {
                const Icon = option.icon;
                const optionId = `${id}-${option.value}`;
                return (
                  <label
                    key={option.value}
                    htmlFor={optionId}
                    className={cn(
                      "relative flex min-h-12 cursor-pointer items-center justify-center gap-2 rounded-lg border border-input px-3 py-2 text-sm font-medium transition-colors has-data-checked:border-primary has-data-checked:bg-accent has-[:focus-visible]:ring-2 has-[:focus-visible]:ring-ring has-[:focus-visible]:ring-offset-2 has-[:focus-visible]:ring-offset-background",
                      option.span,
                    )}
                  >
                    <RadioGroupItem id={optionId} value={option.value} aria-invalid={message ? true : undefined} className="sr-only" />
                    <Icon aria-hidden="true" className="size-4 shrink-0" />
                    {OBSERVATION_SITUATION_LABELS[option.value]}
                    {field.value === option.value ? <Check aria-hidden="true" className="size-4 shrink-0 text-primary" /> : null}
                  </label>
                );
              })}
            </RadioGroup>
            {message ? (
              <div className="mt-2">
                <FieldErrorMessage id={errorId} message={message} />
              </div>
            ) : null}
            {help ? (
              <FieldDescription id={helpId} className="mt-2">
                {help}
              </FieldDescription>
            ) : null}
          </FieldSet>
        );
      }}
    />
  );
}

function SectorField({
  form,
  required,
  locked,
  lockedLoading,
  onUnlock,
  selectedLabel,
  onSector,
}: {
  form: Form;
  required: boolean;
  locked: Sector | null;
  lockedLoading: boolean;
  onUnlock: () => void;
  selectedLabel: string | null;
  onSector: (sector: Sector | null) => void;
}) {
  if (lockedLoading || locked) {
    return (
      <div className="flex flex-col gap-2">
        <span className="text-sm font-medium">Setor</span>
        {locked ? (
          <div className="flex flex-wrap items-center justify-between gap-2">
            <span>{sectorLine(locked)}</span>
            <Button type="button" variant="link" className="h-auto p-0 max-sm:min-h-11" onClick={onUnlock} aria-label={`Trocar o setor ${locked.name}`}>
              Trocar
            </Button>
          </div>
        ) : (
          <Skeleton className="h-6 w-48" />
        )}
      </div>
    );
  }
  return (
    <FormField
      control={form.control}
      name="sector_id"
      label="Setor"
      optional={!required}
      render={({ field, controlProps }) => (
        <SectorCombobox
          {...controlProps}
          ref={field.ref}
          value={field.value}
          selectedLabel={selectedLabel}
          onBlur={field.onBlur}
          onChange={(value, sector) => {
            field.onChange(value);
            onSector(sector);
          }}
        />
      )}
    />
  );
}

function ObservationFields({
  form,
  today,
  sector,
  onSituation,
  dateAsCollapsible,
}: {
  form: Form;
  today: string;
  sector: ReactNode;
  onSituation: (value: ObservationSituation) => void;
  dateAsCollapsible: boolean;
}) {
  const [opened, setOpened] = useState(false);
  const date = useWatch({ control: form.control, name: "date" });
  const dateError = form.formState.errors.date;
  const open = opened || date !== today || Boolean(dateError);
  const dateField = (
    <FormField
      control={form.control}
      name="date"
      label="Data da observação"
      description={dateAsCollapsible ? "Use para registrar depois algo que foi visto em outro dia." : undefined}
      render={({ field, controlProps }) => (
        <DateInput
          {...controlProps}
          ref={field.ref}
          name={field.name}
          value={field.value}
          onBlur={field.onBlur}
          onChange={field.onChange}
          className="max-w-48"
        />
      )}
    />
  );
  return (
    <>
      {sector}
      <FormField
        control={form.control}
        name="point"
        label="Ponto"
        optional
        description="Onde no setor: telhado, portão, a Mulk."
        render={({ field, controlProps }) => (
          <Input {...controlProps} aria-required={undefined} {...field} placeholder="Ex.: telhado" autoComplete="off" className="max-md:h-11 max-md:text-base" />
        )}
      />
      <SituationField form={form} onChange={onSituation} />
      <FormField
        control={form.control}
        name="text"
        label="O que você viu ou fez"
        render={({ field, controlProps }) => (
          <Textarea
            {...controlProps}
            {...field}
            rows={4}
            enterKeyHint="enter"
            placeholder="Ex.: Goteira sobre os sacos de adubo"
            className="max-md:text-base"
          />
        )}
      />
      {dateAsCollapsible ? (
        <Collapsible open={open} onOpenChange={setOpened}>
          <CollapsibleTrigger asChild>
            <Button type="button" variant="ghost" className="group -ml-2 self-start max-sm:min-h-11">
              <ChevronRight aria-hidden="true" className="transition-transform group-data-[state=open]:rotate-90" />
              Foi em outro dia?
            </Button>
          </CollapsibleTrigger>
          <CollapsibleContent className="pt-2">{dateField}</CollapsibleContent>
        </Collapsible>
      ) : (
        dateField
      )}
    </>
  );
}

function ActionFields({
  form,
  today,
  chosen,
  onResponsibles,
  onPriority,
  priorityTouched,
  caretakersMarked,
}: {
  form: Form;
  today: string;
  chosen: MemberChoice[];
  onResponsibles: (members: MemberChoice[]) => void;
  onPriority: () => void;
  priorityTouched: boolean;
  caretakersMarked: boolean;
}) {
  const id = useId();
  const reasonId = `${id}-reason`;
  const errorId = `${id}-error`;
  const [situation, openTask, deadline] = useWatch({ control: form.control, name: ["situation", "openTask", "action.deadline"] });
  const severe = situation === "severe";
  const active = opensTask({ situation, openTask });
  const openError = form.formState.errors.openTask?.message;
  const pastDeadline = isCalendarDate(deadline) && deadline < today;
  return (
    <>
      <Controller
        control={form.control}
        name="openTask"
        render={({ field }) => (
          <div id="tarefa" className="flex scroll-mt-24 flex-col gap-2">
            <div className="flex items-center gap-3">
              <Checkbox
                id={id}
                ref={field.ref}
                checked={severe || field.value}
                aria-disabled={severe ? true : undefined}
                aria-invalid={openError ? true : undefined}
                aria-describedby={[severe ? reasonId : null, openError ? errorId : null].filter(Boolean).join(" ") || undefined}
                onCheckedChange={(checked) => {
                  if (severe) return;
                  field.onChange(checked === true);
                }}
                className="max-md:size-5"
              />
              <label htmlFor={id} className="text-sm font-medium">
                Abrir uma tarefa para resolver isso
              </label>
            </div>
            {severe ? (
              <p id={reasonId} className="text-sm text-muted-foreground">
                {SEVERE_REASON}
              </p>
            ) : null}
            {openError ? <FieldErrorMessage id={errorId} message={openError} /> : null}
          </div>
        )}
      />
      {active ? (
        <>
          <FormField
            control={form.control}
            name="action.title"
            label="O que precisa ser feito"
            render={({ field, controlProps }) => (
              <Input {...controlProps} {...field} autoComplete="off" className="max-md:h-11 max-md:text-base" />
            )}
          />
          <FormField
            control={form.control}
            name="action.responsible_ids"
            label="Responsáveis"
            description={caretakersMarked ? CARETAKERS_HELP : undefined}
            render={({ field, controlProps }) => (
              <MemberCombobox
                {...controlProps}
                ref={field.ref}
                multiple
                max={MAX_RESPONSIBLES}
                maxMessage="Escolha no máximo 10 responsáveis."
                value={field.value}
                selected={chosen}
                onBlur={field.onBlur}
                onChange={(value, members) => {
                  field.onChange(value);
                  onResponsibles(members);
                }}
              />
            )}
          />
          <FormField
            control={form.control}
            name="action.deadline"
            label="Prazo"
            optional
            note={pastDeadline ? PAST_DEADLINE : undefined}
            render={({ field, controlProps }) => (
              <DateInput
                {...controlProps}
                aria-required={undefined}
                ref={field.ref}
                name={field.name}
                value={field.value}
                onBlur={field.onBlur}
                onChange={field.onChange}
                className="max-w-48"
              />
            )}
          />
          <RadioField
            inline
            control={form.control}
            name="action.priority"
            legend="Prioridade"
            options={PRIORITY_OPTIONS}
            description={priorityTouched ? undefined : SUGGESTED_HELP}
            onValueChange={onPriority}
          />
          {chosen.length > 0 ? (
            <p className="text-sm text-muted-foreground">{consequenceText(chosen.map((member) => member.name))}</p>
          ) : null}
        </>
      ) : null}
    </>
  );
}

function TopAlertView({ alert, onRefresh }: { alert: TopAlert; onRefresh: () => void }) {
  return (
    <Alert variant="destructive" role="alert">
      <CircleAlert aria-hidden="true" />
      <AlertDescription className="flex flex-col items-start gap-3">
        <p>{alert.message}</p>
        {alert.refresh ? (
          <Button type="button" variant="outline" className="text-foreground" onClick={onRefresh}>
            {REFRESH_LISTS}
          </Button>
        ) : null}
      </AlertDescription>
    </Alert>
  );
}

function useFindingBehavior(form: Form, initialChosen: MemberChoice[], initialPriorityTouched: boolean) {
  const [chosen, setChosen] = useState<MemberChoice[]>(initialChosen);
  const [responsiblesTouched, setResponsiblesTouched] = useState(initialChosen.length > 0);
  const [caretakersMarked, setCaretakersMarked] = useState(false);
  const [priorityTouched, setPriorityTouched] = useState(initialPriorityTouched);

  const applySector = (sector: Sector | null) => {
    if (responsiblesTouched) return;
    const caretakers = sector ? memberCaretakers(sector) : [];
    setChosen(caretakers);
    setCaretakersMarked(caretakers.length > 0);
    form.setValue(
      "action.responsible_ids",
      caretakers.map((member) => member.user_id),
      { shouldValidate: form.formState.isSubmitted },
    );
  };

  const applySituation = (situation: ObservationSituation) => {
    if (priorityTouched) return;
    form.setValue("action.priority", SUGGESTED_PRIORITY[situation]);
  };

  return {
    chosen,
    caretakersMarked,
    priorityTouched,
    applySector,
    applySituation,
    onResponsibles: (members: MemberChoice[]) => {
      setChosen(members);
      setResponsiblesTouched(true);
      setCaretakersMarked(false);
    },
    onPriority: () => setPriorityTouched(true),
  };
}

function emptyAction(): ObservationFormInput["action"] {
  return { title: "", responsible_ids: [], deadline: "", priority: "" };
}

const urlParsers = {
  setor: parseAsString,
  tarefa: parseAsString,
  situacao: parseAsStringLiteral(SITUATION_VALUES),
};

export function NewObservationPage() {
  const [url] = useQueryStates(urlParsers);
  const canCreate = useCan("observation:create");
  const meId = useMe().data?.id;
  const task = useQuery({ ...taskQueryOptions(url.tarefa ?? ""), enabled: url.tarefa !== null });

  if (!url.tarefa) return canCreate ? <NewObservationForm task={null} sectorPreset={url.setor} situationPreset={url.situacao} /> : <ForbiddenState />;
  if (isApiError(task.error) && task.error.status === 403) return <ForbiddenState />;
  if (isApiError(task.error) && task.error.status === 404) return <NotFoundState listName="Tarefas" listHref="/tarefas/minhas" />;
  if (task.isError) {
    return (
      <div className="mx-auto flex w-full max-w-2xl flex-col gap-4">
        <PageHeader title={NEW_TITLE} />
        <ErrorAlert message={task.error.message} onRetry={() => void task.refetch()} />
      </div>
    );
  }
  if (!task.data) {
    return (
      <div className="mx-auto flex w-full max-w-2xl flex-col gap-4">
        <PageHeader title={NEW_TITLE} />
        <Skeleton className="h-5 w-64" />
      </div>
    );
  }
  const responsible = task.data.responsibles.some((person) => person.user_id === meId);
  if (!canCreate && !responsible) return <ForbiddenState />;
  return <NewObservationForm task={task.data} sectorPreset={url.setor} situationPreset={url.situacao} />;
}

function NewObservationForm({
  task,
  sectorPreset,
  situationPreset,
}: {
  task: Task | null;
  sectorPreset: string | null;
  situationPreset: ObservationSituation | null;
}) {
  const router = useRouter();
  const queryClient = useQueryClient();
  const register = useRegisterObservation();
  const [today] = useState(() => todayInBrasilia());
  const [locked, setLocked] = useState(sectorPreset !== null && task === null);
  const [top, setTop] = useState<TopAlert | null>(null);
  const lockedSector = useQuery({
    queryKey: sectorKeys.detail(sectorPreset ?? ""),
    queryFn: ({ signal }) => fetchSector(sectorPreset ?? "", signal),
    enabled: sectorPreset !== null && task === null,
  });
  const sectors = useSectors();
  const inspection = task === null;
  const cancelPath = task ? taskHref(task.id) : OBSERVATIONS_PATH;
  const form = useForm<ObservationFormInput>({
    resolver: zodResolver(observationSchema({ today, sectorRequired: inspection })),
    mode: "onTouched",
    defaultValues: {
      sector_id: sectorPreset ?? task?.sector?.id ?? null,
      point: "",
      situation: situationPreset ?? "",
      text: "",
      date: today,
      openTask: false,
      action: { ...emptyAction(), priority: situationPreset ? SUGGESTED_PRIORITY[situationPreset] : "" },
    },
  });
  const finding = useFindingBehavior(form, [], false);
  const sectorId = useWatch({ control: form.control, name: "sector_id" });
  const current = sectors.data?.data.find((sector) => sector.id === sectorId) ?? (lockedSector.data?.id === sectorId ? lockedSector.data : null);
  const seenSector = useRef<string | null>(null);

  useEffect(() => {
    if (current && current.id !== seenSector.current) {
      seenSector.current = current.id;
      finding.applySector(current);
    }
  }, [current, finding]);

  if (locked && isApiError(lockedSector.error) && lockedSector.error.status === 404) {
    return <NotFoundState listName="Observações" listHref={OBSERVATIONS_PATH} />;
  }

  const onSubmit = async (values: ObservationFormInput) => {
    setTop(null);
    const body: RegisterObservationBody = {
      text: values.text.trim(),
      situation: values.situation === "" ? null : values.situation,
      ...(values.sector_id ? { sector_id: values.sector_id } : {}),
      ...(values.point.trim() ? { point: values.point.trim() } : {}),
      ...(values.date !== today ? { date: values.date } : {}),
      ...(task ? { task_id: task.id } : {}),
      ...(opensTask(values) ? { action: actionBody(values.action) } : {}),
    };
    try {
      const observation = await register.mutateAsync(body);
      notify.success(savedToast(observation));
      router.push(task ? taskHref(task.id) : observationHref(observation.id));
    } catch (error) {
      if (isApiError(error) && error.status === 404) setTop({ message: error.message, refresh: true });
      if (isApiError(error) && error.status === 403) setTop({ message: error.message, refresh: false });
      throw error;
    }
  };

  const contextLine = task ? `Na tarefa nº ${task.number}: ${task.title}` : INSPECTION_LINE;
  const action = (
    <ActionFields
      form={form}
      today={today}
      chosen={finding.chosen}
      onResponsibles={finding.onResponsibles}
      onPriority={finding.onPriority}
      priorityTouched={finding.priorityTouched}
      caretakersMarked={finding.caretakersMarked}
    />
  );
  const actionFields = ["openTask", "action.title", "action.responsible_ids", "action.deadline", "action.priority"] as const;
  const steps: StepDefinition<ObservationFormInput>[] = [
    {
      id: "observacao",
      title: "A observação",
      fields: ["sector_id", "point", "situation", "text", "date"],
      render: () => (
        <ObservationFields
          form={form}
          today={today}
          dateAsCollapsible
          onSituation={finding.applySituation}
          sector={
            <SectorField
              form={form}
              required={inspection}
              locked={locked ? (lockedSector.data ?? null) : null}
              lockedLoading={locked && lockedSector.isPending}
              onUnlock={() => setLocked(false)}
              selectedLabel={current?.name ?? task?.sector?.name ?? null}
              onSector={finding.applySector}
            />
          }
        />
      ),
    },
    {
      id: "tarefa-obrigatoria",
      title: "Tarefa para resolver",
      description: SEVERE_REASON,
      fields: actionFields,
      appliesWhen: (values) => values.situation === "severe",
      render: () => action,
    },
    {
      id: "tarefa",
      title: "Tarefa",
      optional: true,
      fields: actionFields,
      appliesWhen: (values) => values.situation === "minor" || values.situation === "moderate",
      render: () => action,
    },
  ];

  return (
    <div className="mx-auto flex w-full max-w-2xl flex-col gap-4">
      <PageHeader title={NEW_TITLE} description={contextLine} />
      {top ? (
        <TopAlertView
          alert={top}
          onRefresh={() => {
            setTop(null);
            void queryClient.invalidateQueries({ queryKey: tasksKeys.all });
          }}
        />
      ) : null}
      <StepForm
        form={form}
        steps={steps}
        mode="steps"
        formId={task ? `observacao:tarefa:${task.id}` : "observacao:vistoria"}
        draftVersion={1}
        submitLabel="Registrar observação"
        pendingLabel="Registrando…"
        onSubmit={onSubmit}
        onCancel={() => router.push(cancelPath)}
        apiErrors={API_ERRORS}
        hasPreset={sectorPreset !== null || task !== null || situationPreset !== null}
      />
    </div>
  );
}

export function EditObservationPage({ id }: { id: string }) {
  const canUpdate = useCan("observation:update");
  const observation = useObservation(id);
  if (!canUpdate) return <ForbiddenState />;
  if (isApiError(observation.error) && observation.error.status === 403) return <ForbiddenState />;
  if (isApiError(observation.error) && observation.error.status === 404) {
    return <NotFoundState listName="Observações" listHref={OBSERVATIONS_PATH} />;
  }
  if (observation.isError) {
    return (
      <div className="mx-auto flex w-full max-w-2xl flex-col gap-4">
        <PageHeader title={EDIT_TITLE} />
        <ErrorAlert message={observation.error.message} onRetry={() => void observation.refetch()} />
      </div>
    );
  }
  if (!observation.data) {
    return (
      <div className="mx-auto flex w-full max-w-2xl flex-col gap-4">
        <PageHeader title={EDIT_TITLE} />
        <Skeleton className="h-10 w-full" />
        <Skeleton className="h-24 w-full" />
      </div>
    );
  }
  return <EditObservationForm key={observation.data.id} observation={observation.data} />;
}

function inputOf(observation: Observation): ObservationFormInput {
  return {
    sector_id: observation.sector?.id ?? null,
    point: observation.point ?? "",
    situation: observation.situation,
    text: observation.text,
    date: observation.date,
    openTask: false,
    action: { ...emptyAction(), priority: SUGGESTED_PRIORITY[observation.situation] },
  };
}

export function changesOf(values: ObservationFormInput, observation: Observation): UpdateObservationBody {
  const point = values.point.trim();
  const text = values.text.trim();
  return {
    ...(values.sector_id !== (observation.sector?.id ?? null) ? { sector_id: values.sector_id } : {}),
    ...(point !== (observation.point ?? "") ? { point: point === "" ? null : point } : {}),
    ...(values.situation !== observation.situation && values.situation !== "" ? { situation: values.situation } : {}),
    ...(values.date !== observation.date ? { date: values.date } : {}),
    ...(text !== observation.text ? { text } : {}),
    ...(observation.opened_task === null && opensTask(values) ? { action: actionBody(values.action) } : {}),
  };
}

function OpenedTaskView({ observation }: { observation: Observation }) {
  const task = observation.opened_task;
  if (!task) return null;
  return (
    <div className="flex flex-col gap-3">
      <LabeledValueList>
        <LabeledValue
          label="Tarefa"
          value={
            <span className="flex flex-wrap items-center gap-2">
              <TextLink href={taskHref(task.id)}>{`nº ${task.number} · ${task.title}`}</TextLink>
              <TaskStatusBadge status={task.status} />
              <TaskSituationBadge situation={task.situation} daysLate={null} />
            </span>
          }
        />
        <LabeledValue label="Responsáveis" value={task.responsibles.map(personName).join(", ")} />
        <LabeledValue label="Prazo" value={task.deadline ? formatCalendarDate(task.deadline) : null} />
      </LabeledValueList>
      <p className="text-sm text-muted-foreground">{OPENED_TASK_NOTE}</p>
    </div>
  );
}

function EditObservationForm({ observation }: { observation: Observation }) {
  const router = useRouter();
  const queryClient = useQueryClient();
  const update = useUpdateObservation(observation.id);
  const [today] = useState(() => todayInBrasilia());
  const [top, setTop] = useState<string | null>(null);
  const sectors = useSectors();
  const form = useForm<ObservationFormInput>({
    resolver: zodResolver(
      observationSchema({
        today,
        sectorRequired: observation.record_of.kind === "inspection",
        withAction: observation.opened_task === null,
      }),
    ),
    mode: "onTouched",
    defaultValues: inputOf(observation),
  });
  const finding = useFindingBehavior(form, [], false);
  const sectorId = useWatch({ control: form.control, name: "sector_id" });
  const current = sectors.data?.data.find((sector) => sector.id === sectorId) ?? null;
  const leave = () => router.push(observationHref(observation.id));

  const onSubmit = async (values: ObservationFormInput) => {
    setTop(null);
    try {
      await update.mutateAsync(changesOf(values, observation));
    } catch (error) {
      if (isApiError(error) && error.code === "conflict") setTop(error.message);
      throw error;
    }
    notify.success(EDITED_TOAST);
    leave();
  };

  const refresh = async () => {
    setTop(null);
    await queryClient.invalidateQueries({ queryKey: tasksKeys.all });
  };

  const steps: StepDefinition<ObservationFormInput>[] = [
    {
      id: "observacao",
      title: "A observação",
      fields: ["sector_id", "point", "situation", "text", "date"],
      render: () => (
        <ObservationFields
          form={form}
          today={today}
          dateAsCollapsible={false}
          onSituation={finding.applySituation}
          sector={
            <SectorField
              form={form}
              required={observation.record_of.kind === "inspection"}
              locked={null}
              lockedLoading={false}
              onUnlock={() => undefined}
              selectedLabel={current?.name ?? observation.sector?.name ?? null}
              onSector={finding.applySector}
            />
          }
        />
      ),
    },
    {
      id: "tarefa",
      title: "Tarefa para resolver",
      fields: ["openTask", "action.title", "action.responsible_ids", "action.deadline", "action.priority"],
      appliesWhen: (values) => observation.opened_task === null && isFinding(values.situation),
      render: () => (
        <ActionFields
          form={form}
          today={today}
          chosen={finding.chosen}
          onResponsibles={finding.onResponsibles}
          onPriority={finding.onPriority}
          priorityTouched={finding.priorityTouched}
          caretakersMarked={finding.caretakersMarked}
        />
      ),
    },
    {
      id: "tarefa-aberta",
      title: "Tarefa aberta",
      fields: [],
      appliesWhen: () => observation.opened_task !== null,
      render: () => <OpenedTaskView observation={observation} />,
    },
  ];

  return (
    <div className="mx-auto flex w-full max-w-2xl flex-col gap-4">
      <PageHeader title={EDIT_TITLE} />
      {top ? (
        <Alert variant="destructive" role="alert">
          <CircleAlert aria-hidden="true" />
          <AlertDescription className="flex flex-col items-start gap-3">
            <p>{top}</p>
            <Button type="button" variant="outline" className="text-foreground" onClick={() => void refresh()}>
              Atualizar
            </Button>
          </AlertDescription>
        </Alert>
      ) : null}
      <StepForm
        form={form}
        steps={steps}
        mode="page"
        formId={`observacao:editar:${observation.id}`}
        draftVersion={1}
        submitLabel="Salvar"
        pendingLabel="Salvando…"
        onSubmit={onSubmit}
        onCancel={leave}
        apiErrors={{ ...API_ERRORS, codes: { conflict: "none" } }}
      />
    </div>
  );
}
