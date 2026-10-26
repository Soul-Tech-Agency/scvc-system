"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { Info } from "lucide-react";
import Link from "next/link";
import { useRouter, useSearchParams } from "next/navigation";
import { useEffect, useId, useRef, useState, type KeyboardEvent, type ReactNode } from "react";
import { Controller, useForm, useFormState, useWatch, type UseFormReturn } from "react-hook-form";

import { ErrorAlert } from "@/components/shared/error-state";
import { FormActions } from "@/components/shared/form-actions";
import { Form } from "@/components/shared/form";
import { FieldErrorMessage, FormField } from "@/components/shared/form-field";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { LabeledValue, LabeledValueList } from "@/components/shared/labeled-value";
import { NotFoundState } from "@/components/shared/not-found-state";
import { PageBreadcrumb } from "@/components/shared/page-breadcrumb";
import { PageHeader } from "@/components/shared/page-header";
import { SubmitButton } from "@/components/shared/submit-button";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { FieldDescription, FieldLegend, FieldSet } from "@/components/ui/field";
import { InputGroup, InputGroupAddon, InputGroupInput, InputGroupText } from "@/components/ui/input-group";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Skeleton } from "@/components/ui/skeleton";
import { useCan } from "@/lib/account/active-company-context";
import { errorMessage, isApiError } from "@/lib/api/api-error";
import { formatCalendarDate, formatTime } from "@/lib/formatters";
import { FORM_ALERT_ERROR, type ApiErrorOptions } from "@/lib/form-errors";
import { notify } from "@/lib/notify";
import { useNow } from "@/lib/use-now";

import { useSilos, type Silo } from "../api/dryers";
import { useAddReading, useShift, useUpdateReading, type Reading, type Shift } from "../api/shifts";
import {
  PERIOD_LABELS,
  READ_ONLY_TEXT,
  REMOVED_DRYER,
  formatMoisture,
  formatTemperature,
  oneDecimal,
  shiftTitle,
  shiftWindowText,
  temperatureNames,
} from "../lib/labels";
import { SHIFTS_PATH, shiftHref } from "../lib/paths";
import { slotByTime, slotOfReading, slotState, slotsOf, suggestSlot, type Slot } from "../lib/slots";
import {
  VALUE_FIELDS,
  addBodyOf,
  emptyReading,
  readingInputOf,
  readingSchema,
  updateBodyOf,
  type ReadingInput,
  type ValueField,
} from "../schemas/reading-schema";
import { RecordSelect } from "./record-select";
import { RemoveReadingDialog } from "./remove-reading-dialog";
import { SAVED_PARAM } from "./shift-page";
import { SiloDialog } from "./silo-dialog";

export const READING_TEXTS = {
  newTitle: "Nova leitura",
  time: "Hora",
  timePlaceholder: "Escolha a hora",
  nextFree: "Próxima hora sem leitura.",
  taken: "Já tem leitura",
  notYet: "Ainda não chegou",
  allTaken: "Todos os horários deste turno já têm leitura. Edite uma leitura.",
  values: "Valores da leitura",
  valuesHelp: "Preencha o que você mediu. Pelo menos um valor.",
  moistureIn: "Umidade de entrada",
  moistureOut: "Umidade de saída",
  silo: "Silo",
  siloPlaceholder: "Escolha o silo",
  createSilo: "Cadastrar silo",
  noSilos: "Nenhum silo cadastrado.",
  noSiloPermission: "Você não tem permissão para ver os silos.",
  save: "Salvar leitura",
  saveAnother: "Salvar e adicionar outra",
  saving: "Salvando…",
  saved: "Leitura salva.",
  changesSaved: "Alterações salvas.",
  remove: "Remover leitura",
  refreshLists: "Atualizar listas",
  refresh: "Atualizar",
  back: "Voltar",
};

const API_ERRORS: ApiErrorOptions<ReadingInput> = {
  fields: { read_at: "time", "temperatures.0": "t0", "temperatures.1": "t1", "temperatures.2": "t2" },
  codes: { reading_exists: "time", not_found: "alert", conflict: "alert", forbidden: "alert" },
};

type ReadingForm = UseFormReturn<ReadingInput>;

function upToNowText(next: Slot | undefined): string {
  return next ? `As leituras até agora já foram registradas. A próxima é às ${next.time}.` : READING_TEXTS.allTaken;
}

function previousReading(shift: Shift, slot: Slot | undefined, exceptId?: string): Reading | undefined {
  if (!slot) return undefined;
  return shift.readings.filter((reading) => reading.id !== exceptId && Date.parse(reading.read_at) < slot.ms).at(-1);
}

export function previousText(reading: Reading, names: readonly string[]): string {
  const parts = [
    reading.moisture_in === null ? null : `entrada ${formatMoisture(reading.moisture_in)}`,
    reading.moisture_out === null ? null : `saída ${formatMoisture(reading.moisture_out)}`,
  ].filter(Boolean);
  const temperatures = names
    .map((name, index) => {
      const value = reading.temperatures[index];
      return value == null ? null : `${name} ${oneDecimal(value)}`;
    })
    .filter(Boolean);
  if (temperatures.length > 0) parts.push(`${temperatures.join(" · ")} °C`);
  return `Leitura anterior, às ${formatTime(reading.read_at)}: ${parts.join(", ")}.`;
}

function slotLabel(slot: Slot): string {
  return slot.nextDay ? `${slot.time} · ${slot.date}` : slot.time;
}

function TimeField({ form, slots, shift, now, exceptId, hint }: { form: ReadingForm; slots: Slot[]; shift: Shift; now: number; exceptId?: string; hint: string | null }) {
  const id = useId();
  const periodHelp = `Turno ${PERIOD_LABELS[shift.period]}: das ${slots[0].time} às ${slots[slots.length - 1].time}.`;
  return (
    <Controller
      control={form.control}
      name="time"
      render={({ field, fieldState }) => {
        const message = fieldState.error?.message;
        const describedBy = [`${id}-help`, hint ? `${id}-hint` : null, message ? `${id}-error` : null].filter(Boolean).join(" ");
        return (
          <div className="flex flex-col gap-2" data-invalid={message ? true : undefined}>
            <label htmlFor={id} className="text-sm font-medium">
              {READING_TEXTS.time}
            </label>
            <Select
              value={field.value}
              onValueChange={(value) => {
                field.onChange(value);
                field.onBlur();
              }}
            >
              <SelectTrigger id={id} ref={field.ref} className="w-full max-md:h-11" aria-invalid={message ? true : undefined} aria-describedby={describedBy}>
                <SelectValue placeholder={READING_TEXTS.timePlaceholder} />
              </SelectTrigger>
              <SelectContent position="popper" align="start" className="max-h-80">
                {slots.map((slot) => {
                  const state = slotState(slot, shift.readings, now, exceptId);
                  const reason = state === "taken" ? READING_TEXTS.taken : state === "future" ? READING_TEXTS.notYet : null;
                  return (
                    <SelectItem
                      key={slot.index}
                      value={slot.time}
                      disabled={state !== "free"}
                      textValue={slot.time}
                      className="tabular-nums max-md:min-h-11"
                    >
                      <span className="flex gap-3">
                        <span>{slotLabel(slot)}</span>
                        {reason ? (
                          <span className="text-muted-foreground">
                            <span className="sr-only">, </span>
                            {reason}
                          </span>
                        ) : null}
                      </span>
                    </SelectItem>
                  );
                })}
              </SelectContent>
            </Select>
            <FieldDescription id={`${id}-help`}>{periodHelp}</FieldDescription>
            {hint ? <FieldDescription id={`${id}-hint`}>{hint}</FieldDescription> : null}
            {message ? <FieldErrorMessage id={`${id}-error`} message={message} /> : null}
          </div>
        );
      }}
    />
  );
}

function DecimalField({
  form,
  name,
  label,
  unit,
  unitText,
  onEnter,
  groupInvalid,
}: {
  form: ReadingForm;
  name: ValueField;
  label: string;
  unit: string;
  unitText: string;
  onEnter: (event: KeyboardEvent<HTMLInputElement>) => void;
  groupInvalid: boolean;
}) {
  return (
    <FormField
      control={form.control}
      name={name}
      label={
        <>
          {label}
          <span className="sr-only">{`, ${unitText}`}</span>
        </>
      }
      className="min-w-0"
      render={({ field, controlProps }) => (
        <InputGroup className="max-md:h-11">
          <InputGroupInput
            {...controlProps}
            {...field}
            aria-invalid={controlProps["aria-invalid"] ?? (groupInvalid && name === "moisture_in" ? true : undefined)}
            inputMode="decimal"
            enterKeyHint="next"
            autoComplete="off"
            className="text-right text-base tabular-nums"
            onKeyDown={onEnter}
          />
          <InputGroupAddon align="inline-end">
            <InputGroupText aria-hidden="true">{unit}</InputGroupText>
          </InputGroupAddon>
        </InputGroup>
      )}
    />
  );
}

function submitOnEnter(event: KeyboardEvent<HTMLButtonElement>) {
  if (event.key !== "Enter") return;
  event.preventDefault();
  event.currentTarget.form?.requestSubmit();
}

function SiloField({ form, onCreate, defaultToOnly }: { form: ReadingForm; onCreate: () => void; defaultToOnly: boolean }) {
  const canRead = useCan("dryer:read");
  const canCreate = useCan("dryer:create");
  const silos = useSilos({}, { enabled: canRead });
  const rows = silos.data?.data ?? [];
  const only = defaultToOnly && rows.length === 1 ? rows[0].id : null;
  useEffect(() => {
    if (only && !form.getValues("silo_id")) form.setValue("silo_id", only);
  }, [only, form]);
  let body: ReactNode = null;
  if (!canRead) body = <p className="text-sm text-muted-foreground">{READING_TEXTS.noSiloPermission}</p>;
  else if (silos.isPending) body = <Skeleton className="h-11 md:h-9" />;
  else if (rows.length === 0)
    body = (
      <div className="flex flex-col items-start gap-2">
        <p className="text-sm text-muted-foreground">{READING_TEXTS.noSilos}</p>
        {canCreate ? (
          <Button type="button" variant="outline" onClick={onCreate} className="max-md:h-11">
            {READING_TEXTS.createSilo}
          </Button>
        ) : null}
      </div>
    );
  if (body) {
    return (
      <div className="flex flex-col gap-2">
        <span className="text-sm font-medium">{READING_TEXTS.silo}</span>
        {body}
      </div>
    );
  }
  return (
    <FormField
      control={form.control}
      name="silo_id"
      label={READING_TEXTS.silo}
      optional
      render={({ field, controlProps }) => (
        <RecordSelect
          {...controlProps}
          ref={field.ref}
          value={field.value}
          onChange={field.onChange}
          onBlur={field.onBlur}
          onKeyDown={submitOnEnter}
          options={rows}
          placeholder={READING_TEXTS.siloPlaceholder}
          createLabel={canCreate ? READING_TEXTS.createSilo : undefined}
          onCreate={onCreate}
        />
      )}
    />
  );
}

function ValuesGroup({ form, names, previous }: { form: ReadingForm; names: readonly string[]; previous: string | null }) {
  const id = useId();
  const { errors } = useFormState({ control: form.control, name: "group" });
  const groupError = errors.group?.message;
  const order: ValueField[] = [...VALUE_FIELDS];
  const onEnter = (name: ValueField) => (event: KeyboardEvent<HTMLInputElement>) => {
    if (event.key !== "Enter") return;
    event.preventDefault();
    const next = order[order.indexOf(name) + 1];
    if (next) form.setFocus(next);
    else form.setFocus("silo_id");
  };
  const describedBy = [`${id}-help`, groupError ? `${id}-error` : null, previous ? `${id}-previous` : null].filter(Boolean).join(" ");
  return (
    <FieldSet aria-describedby={describedBy} data-invalid={groupError ? true : undefined} className="gap-3">
      <FieldLegend variant="label">{READING_TEXTS.values}</FieldLegend>
      <FieldDescription id={`${id}-help`}>{READING_TEXTS.valuesHelp}</FieldDescription>
      <div className="grid grid-cols-2 gap-2">
        <DecimalField form={form} name="moisture_in" label={READING_TEXTS.moistureIn} unit="%" unitText="em porcentagem" onEnter={onEnter("moisture_in")} groupInvalid={Boolean(groupError)} />
        <DecimalField form={form} name="moisture_out" label={READING_TEXTS.moistureOut} unit="%" unitText="em porcentagem" onEnter={onEnter("moisture_out")} groupInvalid={false} />
      </div>
      <div className="grid grid-cols-3 gap-2 max-[339px]:grid-cols-1">
        {(["t0", "t1", "t2"] as const).map((name, index) => (
          <DecimalField key={name} form={form} name={name} label={names[index]} unit="°C" unitText="em graus Celsius" onEnter={onEnter(name)} groupInvalid={false} />
        ))}
      </div>
      {groupError ? <FieldErrorMessage id={`${id}-error`} message={groupError} /> : null}
      {previous ? (
        <p id={`${id}-previous`} className="text-sm text-muted-foreground">
          {previous}
        </p>
      ) : null}
    </FieldSet>
  );
}

function TopAction({ form, onRefresh }: { form: ReadingForm; onRefresh: () => void }) {
  const { errors } = useFormState({ control: form.control });
  const type = errors.root?.api?.type;
  if (type !== "not_found" && type !== "conflict") return null;
  return (
    <Button
      type="button"
      variant="outline"
      className="self-start"
      onClick={() => {
        form.clearErrors(FORM_ALERT_ERROR);
        onRefresh();
      }}
    >
      {type === "conflict" ? READING_TEXTS.refresh : READING_TEXTS.refreshLists}
    </Button>
  );
}

function initialSilo(shift: Shift): string | null {
  return shift.readings.at(-1)?.silo_id ?? null;
}

function ReadingEditor({ shift, reading, refetch }: { shift: Shift; reading: Reading | null; refetch: () => void }) {
  const router = useRouter();
  const searchParams = useSearchParams();
  const now = useNow();
  const add = useAddReading(shift.id);
  const update = useUpdateReading(shift.id);
  const slots = slotsOf(shift.starts_at);
  const names = temperatureNames(shift.temperature_names);
  const another = useRef(false);
  const focusValues = useRef(false);
  const [status, setStatus] = useState("");
  const [creatingSilo, setCreatingSilo] = useState(false);

  const [initial] = useState<ReadingInput>(() => {
    if (reading) return readingInputOf(reading, slotOfReading(slots, reading)?.time ?? "");
    const asked = slotByTime(slots, searchParams.get("hora"));
    const askedFree = asked && slotState(asked, shift.readings, Date.now()) === "free" ? asked : undefined;
    return emptyReading((askedFree ?? suggestSlot(slots, shift.readings, Date.now()))?.time ?? "", initialSilo(shift));
  });
  const [suggested, setSuggested] = useState<string>(() => (reading ? "" : (suggestSlot(slots, shift.readings, Date.now())?.time ?? "")));
  const form = useForm<ReadingInput>({ resolver: zodResolver(readingSchema), mode: "onTouched", defaultValues: initial });
  const time = useWatch({ control: form.control, name: "time" });
  const { isSubmitting } = useFormState({ control: form.control });
  const chosen = slotByTime(slots, time);
  const previous = previousReading(shift, chosen, reading?.id);

  useEffect(() => {
    if (isSubmitting || !focusValues.current) return;
    focusValues.current = false;
    form.setFocus("moisture_in");
  }, [isSubmitting, form]);

  const nextFuture = slots.find((slot) => slotState(slot, shift.readings, now, reading?.id) === "future");
  let hint: string | null = null;
  if (!reading && time === "") hint = upToNowText(nextFuture);
  else if (!reading && time === suggested) hint = READING_TEXTS.nextFree;

  const onSubmit = async (values: ReadingInput) => {
    const slot = slotByTime(slots, values.time);
    if (!slot) return;
    try {
      if (reading) {
        const body = updateBodyOf(values, initial, slot.at);
        if (Object.keys(body).length > 0) await update.mutateAsync({ readingId: reading.id, body });
        notify.success(READING_TEXTS.changesSaved);
        router.push(`${shiftHref(shift.id)}?${SAVED_PARAM}=${reading.id}`);
        return;
      }
      const saved = await add.mutateAsync(addBodyOf(values, slot.at));
      notify.success(READING_TEXTS.saved);
      const created = saved.readings.find((item) => slotOfReading(slots, item)?.index === slot.index);
      if (!another.current) {
        router.push(created ? `${shiftHref(shift.id)}?${SAVED_PARAM}=${created.id}` : shiftHref(shift.id));
        return;
      }
      const next = suggestSlot(slots, saved.readings, Date.now(), slot);
      form.reset(emptyReading(next?.time ?? "", values.silo_id));
      setSuggested(next?.time ?? "");
      setStatus(`Leitura das ${slot.time} salva. ${next ? `Próxima hora sem leitura: ${next.time}.` : "As leituras até agora já foram registradas."}`);
      focusValues.current = true;
    } catch (error) {
      if (isApiError(error) && error.code === "reading_exists") refetch();
      throw error;
    } finally {
      another.current = false;
    }
  };

  const saveAnother = (className: string) => (
    <SubmitButton pendingLabel={READING_TEXTS.saving} variant="outline" className={className} onClick={() => (another.current = true)}>
      {READING_TEXTS.saveAnother}
    </SubmitButton>
  );

  return (
    <>
      <p aria-live="polite" className="sr-only">
        {status}
      </p>
      <Form form={form} onSubmit={onSubmit} apiErrors={API_ERRORS} className="flex max-w-3xl flex-col gap-6">
        <TopAction form={form} onRefresh={refetch} />
        <TimeField form={form} slots={slots} shift={shift} now={now} exceptId={reading?.id} hint={hint} />
        <ValuesGroup form={form} names={names} previous={previous ? previousText(previous, names) : null} />
        <SiloField form={form} onCreate={() => setCreatingSilo(true)} defaultToOnly={!reading && initialSilo(shift) === null} />
        {reading ? null : saveAnother("h-11 w-full md:hidden")}
        <FormActions
          submitLabel={reading ? "Salvar" : READING_TEXTS.save}
          pendingLabel={READING_TEXTS.saving}
          secondaryAction={reading ? undefined : saveAnother("")}
          onCancel={() => router.push(shiftHref(shift.id))}
        />
      </Form>
      <SiloDialog
        open={creatingSilo}
        onOpenChange={setCreatingSilo}
        onSaved={(silo: Silo) => form.setValue("silo_id", silo.id, { shouldDirty: true })}
      />
    </>
  );
}

function ReadingView({ shift, reading }: { shift: Shift; reading: Reading }) {
  const names = temperatureNames(shift.temperature_names);
  return (
    <div className="flex max-w-3xl flex-col gap-6">
      <Alert variant="info" role="status">
        <Info aria-hidden="true" />
        <AlertDescription>{READ_ONLY_TEXT}</AlertDescription>
      </Alert>
      <LabeledValueList>
        <LabeledValue label={READING_TEXTS.time} value={formatTime(reading.read_at)} />
        <LabeledValue label={READING_TEXTS.moistureIn} value={reading.moisture_in === null ? null : formatMoisture(reading.moisture_in)} />
        <LabeledValue label={READING_TEXTS.moistureOut} value={reading.moisture_out === null ? null : formatMoisture(reading.moisture_out)} />
        {names.map((name, index) => (
          <LabeledValue key={name} label={name} value={reading.temperatures[index] == null ? null : formatTemperature(reading.temperatures[index])} />
        ))}
        <LabeledValue label={READING_TEXTS.silo} value={reading.silo_name} />
      </LabeledValueList>
      <Button asChild variant="outline" className="self-start max-md:h-11">
        <Link href={shiftHref(shift.id)}>{READING_TEXTS.back}</Link>
      </Button>
    </div>
  );
}

export function ReadingFormPage({ shiftId, readingId }: { shiftId: string; readingId?: string }) {
  const router = useRouter();
  const [removing, setRemoving] = useState(false);
  const canCreate = useCan("drying_shift:create");
  const canRead = useCan("drying_shift:read");
  const canUpdate = useCan("drying_shift:update");
  const shift = useShift(shiftId);
  const allowed = readingId ? canRead || canUpdate : canCreate;
  if (!allowed) return <ForbiddenState />;
  if (isApiError(shift.error) && shift.error.status === 404 && !shift.data) return <NotFoundState listName="turnos" listHref={SHIFTS_PATH} />;
  if (isApiError(shift.error) && shift.error.status === 403) return <ForbiddenState />;

  const data = shift.data;
  const reading = readingId ? data?.readings.find((item) => item.id === readingId) : undefined;
  if (data && readingId && !reading) return <NotFoundState listName="turnos" listHref={SHIFTS_PATH} />;

  const title = reading ? `Editar leitura das ${formatTime(reading.read_at)}` : readingId ? "Leitura" : READING_TEXTS.newTitle;
  const trail = data
    ? ([
        { label: "Turnos", href: SHIFTS_PATH },
        { label: shiftTitle(data), href: shiftHref(data.id) },
      ] as const)
    : ([{ label: "Turnos", href: SHIFTS_PATH }] as const);

  return (
    <div className="flex flex-col">
      <PageHeader
        title={title}
        breadcrumb={<PageBreadcrumb trail={trail} current={readingId ? "Leitura" : READING_TEXTS.newTitle} />}
        actions={
          reading && canUpdate ? (
            <Button type="button" variant="outline" className="border-destructive text-destructive max-md:h-11" onClick={() => setRemoving(true)}>
              {READING_TEXTS.remove}
            </Button>
          ) : null
        }
        description={
          data ? (
            <span className="flex flex-col">
              <span>{`${data.dryer_name ?? REMOVED_DRYER} · ${PERIOD_LABELS[data.period]} de ${formatCalendarDate(data.date)}`}</span>
              <span>{shiftWindowText(data)}</span>
            </span>
          ) : undefined
        }
      />
      {data ? (
        reading && !canUpdate ? (
          <ReadingView shift={data} reading={reading} />
        ) : (
          <ReadingEditor key={readingId ?? "new"} shift={data} reading={reading ?? null} refetch={() => void shift.refetch()} />
        )
      ) : shift.error ? (
        <ErrorAlert message={errorMessage(shift.error)} onRetry={() => void shift.refetch()} />
      ) : (
        <div role="status" aria-busy="true" className="flex max-w-3xl flex-col gap-4">
          <span className="sr-only">Carregando…</span>
          {Array.from({ length: 4 }, (_, index) => (
            <Skeleton key={index} className="h-11" />
          ))}
        </div>
      )}
      {reading ? (
        <RemoveReadingDialog
          shiftId={shiftId}
          reading={reading}
          open={removing}
          onOpenChange={setRemoving}
          onRemoved={() => router.push(shiftHref(shiftId))}
          onConflict={() => void shift.refetch()}
        />
      ) : null}
    </div>
  );
}
