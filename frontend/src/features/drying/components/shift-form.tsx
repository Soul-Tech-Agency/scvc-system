"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { ChevronDown, Info, Moon, Sun } from "lucide-react";
import Link from "next/link";
import { useRouter, useSearchParams } from "next/navigation";
import { useEffect, useId, useState } from "react";
import { Controller, useForm, useFormState, useWatch, type UseFormReturn } from "react-hook-form";

import { DateInput } from "@/components/shared/date-input";
import { FormActions } from "@/components/shared/form-actions";
import { Form } from "@/components/shared/form";
import { FieldErrorMessage, FormField } from "@/components/shared/form-field";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { MemberCombobox, type MemberChoice } from "@/components/shared/member-combobox";
import { PageBreadcrumb } from "@/components/shared/page-breadcrumb";
import { PageHeader } from "@/components/shared/page-header";
import { ProductCombobox } from "@/components/shared/product-combobox";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Collapsible, CollapsibleContent, CollapsibleTrigger } from "@/components/ui/collapsible";
import { FieldDescription, FieldLegend, FieldSet } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { RadioGroup, RadioGroupItem } from "@/components/ui/radio-group";
import { Skeleton } from "@/components/ui/skeleton";
import { Textarea } from "@/components/ui/textarea";
import { useCan } from "@/lib/account/active-company-context";
import { useMe } from "@/lib/account/queries";
import { FORM_ALERT_ERROR, type ApiErrorOptions } from "@/lib/form-errors";
import { notify } from "@/lib/notify";

import { useDryers, type Dryer } from "../api/dryers";
import { useRegisterShift, type ShiftPeriod } from "../api/shifts";
import { TEXT_MAX } from "../lib/labels";
import { SHIFTS_PATH, shiftHref } from "../lib/paths";
import { suggestedShift } from "../lib/slots";
import { registerBodyOf, shiftSchema, type ShiftInput, type ShiftValues } from "../schemas/shift-schema";
import { DryerDialog } from "./dryer-dialog";
import { RecordSelect } from "./record-select";

export const SHIFT_FORM_TEXTS = {
  title: "Abrir turno",
  dryer: "Secador",
  dryerPlaceholder: "Escolha o secador",
  createDryer: "Cadastrar secador",
  noDryers: "Nenhum secador cadastrado.",
  askOwner: "Peça a um dono da companhia para cadastrar o secador.",
  noDryerPermission: "Você não tem permissão para ver os secadores.",
  period: "Turno",
  day: "Dia",
  dayWindow: "07:00 às 19:00",
  night: "Noite",
  nightWindow: "19:00 às 07:00 do dia seguinte",
  date: "Data do turno",
  dateHelp: "O turno é da data em que ele começa.",
  details: "Mais detalhes (opcional)",
  operator: "Operador",
  helper: "Ajudante",
  helperHelp: "O nome de quem ajuda no turno.",
  product: "Grão",
  productHelp: "O grão que está secando.",
  notes: "Observações",
  submit: "Abrir turno",
  pending: "Abrindo…",
  opened: "Turno aberto.",
  sameDate: "Ver os turnos desta data",
  refreshLists: "Atualizar listas",
};

const API_ERRORS: ApiErrorOptions<ShiftInput> = {
  codes: { shift_exists: "period", not_found: "alert", forbidden: "alert", conflict: "toast" },
};

type ShiftForm = UseFormReturn<ShiftInput, unknown, ShiftValues>;

function suggestionLine(time: string): string {
  return `Sugerido pelo horário de agora (${time}).`;
}

function PeriodOption({ value, label, line, icon: Icon, invalid }: { value: ShiftPeriod; label: string; line: string; icon: typeof Sun; invalid: boolean }) {
  const id = useId();
  return (
    <label
      htmlFor={id}
      className="flex min-h-11 cursor-pointer items-center gap-3 rounded-lg border border-input px-3 py-2 transition-colors has-data-checked:border-primary has-data-checked:bg-accent has-[:focus-visible]:ring-2 has-[:focus-visible]:ring-ring has-[:focus-visible]:ring-offset-2 has-[:focus-visible]:ring-offset-background"
    >
      <RadioGroupItem id={id} value={value} aria-invalid={invalid || undefined} aria-labelledby={`${id}-label`} aria-describedby={`${id}-line`} />
      <Icon aria-hidden="true" className="size-4 text-muted-foreground" />
      <span className="flex flex-col">
        <span id={`${id}-label`} className="text-sm font-medium">
          {label}
        </span>
        <span id={`${id}-line`} className="text-sm text-muted-foreground">
          {line}
        </span>
      </span>
    </label>
  );
}

function PeriodField({ form, suggestion }: { form: ShiftForm; suggestion: string | null }) {
  const id = useId();
  const dryerId = useWatch({ control: form.control, name: "dryer_id" });
  const date = useWatch({ control: form.control, name: "date" });
  return (
    <Controller
      control={form.control}
      name="period"
      render={({ field, fieldState }) => {
        const message = fieldState.error?.message;
        const exists = fieldState.error?.type === "shift_exists";
        const describedBy = [message ? `${id}-error` : null, suggestion ? `${id}-hint` : null].filter(Boolean).join(" ") || undefined;
        return (
          <FieldSet data-invalid={message ? true : undefined} className="gap-2" aria-describedby={describedBy}>
            <FieldLegend variant="label">{SHIFT_FORM_TEXTS.period}</FieldLegend>
            <RadioGroup
              ref={field.ref}
              tabIndex={-1}
              name={field.name}
              value={field.value}
              onValueChange={(value) => {
                field.onChange(value);
                field.onBlur();
              }}
              className="flex flex-col gap-2 md:flex-row"
            >
              <PeriodOption value="day" label={SHIFT_FORM_TEXTS.day} line={SHIFT_FORM_TEXTS.dayWindow} icon={Sun} invalid={Boolean(message)} />
              <PeriodOption value="night" label={SHIFT_FORM_TEXTS.night} line={SHIFT_FORM_TEXTS.nightWindow} icon={Moon} invalid={Boolean(message)} />
            </RadioGroup>
            {suggestion ? <FieldDescription id={`${id}-hint`}>{suggestion}</FieldDescription> : null}
            {message ? <FieldErrorMessage id={`${id}-error`} message={message} /> : null}
            {exists && dryerId && date ? (
              <Link
                href={`${SHIFTS_PATH}?secador=${dryerId}&periodo=personalizado&de=${date}&ate=${date}`}
                className="self-start text-sm font-medium text-primary underline-offset-4 hover:underline"
              >
                {SHIFT_FORM_TEXTS.sameDate}
              </Link>
            ) : null}
          </FieldSet>
        );
      }}
    />
  );
}

function DryerField({ form, onCreate }: { form: ShiftForm; onCreate: () => void }) {
  const canRead = useCan("dryer:read");
  const canCreate = useCan("dryer:create");
  const dryers = useDryers({}, { enabled: canRead });
  const rows = dryers.data?.data ?? [];

  useEffect(() => {
    const only = dryers.data?.data;
    if (only?.length === 1 && form.getValues("dryer_id") === null) form.setValue("dryer_id", only[0].id);
  }, [dryers.data, form]);

  if (!canRead) {
    return (
      <div className="flex flex-col gap-2">
        <span className="text-sm font-medium">{SHIFT_FORM_TEXTS.dryer}</span>
        <Alert variant="info" role="status">
          <Info aria-hidden="true" />
          <AlertDescription>{SHIFT_FORM_TEXTS.noDryerPermission}</AlertDescription>
        </Alert>
      </div>
    );
  }
  if (dryers.isPending) {
    return (
      <div className="flex flex-col gap-2">
        <span className="text-sm font-medium">{SHIFT_FORM_TEXTS.dryer}</span>
        <Skeleton className="h-11 md:h-9" />
      </div>
    );
  }
  if (rows.length === 0) {
    return (
      <div className="flex flex-col items-start gap-2">
        <span className="text-sm font-medium">{SHIFT_FORM_TEXTS.dryer}</span>
        <p className="text-sm text-muted-foreground">{SHIFT_FORM_TEXTS.noDryers}</p>
        {canCreate ? (
          <Button type="button" variant="outline" onClick={onCreate} className="max-md:h-11">
            {SHIFT_FORM_TEXTS.createDryer}
          </Button>
        ) : (
          <p className="text-sm text-muted-foreground">{SHIFT_FORM_TEXTS.askOwner}</p>
        )}
      </div>
    );
  }
  return (
    <FormField
      control={form.control}
      name="dryer_id"
      label={SHIFT_FORM_TEXTS.dryer}
      render={({ field, controlProps }) => (
        <RecordSelect
          {...controlProps}
          ref={field.ref}
          value={field.value}
          onChange={field.onChange}
          onBlur={field.onBlur}
          options={rows}
          placeholder={SHIFT_FORM_TEXTS.dryerPlaceholder}
          createLabel={canCreate ? SHIFT_FORM_TEXTS.createDryer : undefined}
          onCreate={onCreate}
        />
      )}
    />
  );
}

function DetailsSection({ form, operatorName }: { form: ShiftForm; operatorName: string }) {
  const [opened, setOpened] = useState(false);
  const { errors } = useFormState({ control: form.control, name: ["operator_user_id", "helper_name", "product_id", "notes"] });
  const hasError = Boolean(errors.operator_user_id ?? errors.helper_name ?? errors.product_id ?? errors.notes);
  const open = opened || hasError;
  return (
    <Collapsible open={open} onOpenChange={setOpened}>
      <CollapsibleTrigger asChild>
        <Button type="button" variant="ghost" className="-ml-3 max-md:h-11" aria-expanded={open}>
          <ChevronDown aria-hidden="true" className={open ? "rotate-180" : undefined} />
          {SHIFT_FORM_TEXTS.details}
        </Button>
      </CollapsibleTrigger>
      {open ? null : <p className="text-sm text-muted-foreground">{`${SHIFT_FORM_TEXTS.operator}: ${operatorName}`}</p>}
      <CollapsibleContent className="flex flex-col gap-4 pt-2">
        <ShiftDetailsFields form={form} />
      </CollapsibleContent>
    </Collapsible>
  );
}

export function ShiftDetailsFields({ form, operator }: { form: ShiftForm; operator?: MemberChoice | null }) {
  const control = form.control;
  return (
    <>
      <FormField
        control={control}
        name="operator_user_id"
        label={SHIFT_FORM_TEXTS.operator}
        render={({ field, controlProps }) => (
          <MemberCombobox
            {...controlProps}
            ref={field.ref}
            label={SHIFT_FORM_TEXTS.operator}
            placeholder="Escolha o operador"
            value={field.value}
            selected={operator ?? null}
            onBlur={field.onBlur}
            onChange={(next) => field.onChange(next)}
          />
        )}
      />
      <FormField
        control={control}
        name="helper_name"
        label={SHIFT_FORM_TEXTS.helper}
        optional
        description={SHIFT_FORM_TEXTS.helperHelp}
        render={({ field, controlProps }) => <Input {...controlProps} {...field} autoComplete="off" maxLength={TEXT_MAX} className="max-md:h-11" />}
      />
      <FormField
        control={control}
        name="product_id"
        label={SHIFT_FORM_TEXTS.product}
        optional
        description={SHIFT_FORM_TEXTS.productHelp}
        render={({ field, controlProps }) => (
          <ProductCombobox
            {...controlProps}
            ref={field.ref}
            category="grain"
            label={SHIFT_FORM_TEXTS.product}
            placeholder="Escolha o grão"
            clearLabel="Limpar o grão"
            value={field.value}
            onBlur={field.onBlur}
            onChange={(next) => field.onChange(next)}
          />
        )}
      />
      <FormField
        control={control}
        name="notes"
        label={SHIFT_FORM_TEXTS.notes}
        optional
        render={({ field, controlProps }) => <Textarea {...controlProps} {...field} rows={2} maxLength={TEXT_MAX} />}
      />
    </>
  );
}

function ShiftCreateForm() {
  const router = useRouter();
  const searchParams = useSearchParams();
  const me = useMe().data;
  const canReadDryers = useCan("dryer:read");
  const register = useRegisterShift();
  const [suggestion] = useState(() => suggestedShift(new Date()));
  const [creatingDryer, setCreatingDryer] = useState(false);
  const meId = me?.id ?? null;
  const form = useForm<ShiftInput, unknown, ShiftValues>({
    resolver: zodResolver(shiftSchema(suggestion.date)),
    mode: "onTouched",
    defaultValues: {
      dryer_id: searchParams.get("secador"),
      period: suggestion.period,
      date: suggestion.date,
      operator_user_id: meId,
      helper_name: "",
      product_id: null,
      notes: "",
    },
  });
  const { dirtyFields } = useFormState({ control: form.control, name: "period" });

  useEffect(() => {
    if (meId && form.getValues("operator_user_id") === null) form.reset({ ...form.getValues(), operator_user_id: meId }, { keepDirtyValues: true });
  }, [meId, form]);

  const onSubmit = async (values: ShiftValues) => {
    const shift = await register.mutateAsync(registerBodyOf(values, meId));
    notify.success(SHIFT_FORM_TEXTS.opened);
    router.push(shiftHref(shift.id));
  };

  const root = form.formState.errors.root?.api;
  const notFound = root?.type === "not_found";

  return (
    <Form form={form} onSubmit={onSubmit} apiErrors={API_ERRORS} className="flex max-w-2xl flex-col gap-6">
      {notFound ? (
        <Button type="button" variant="outline" className="self-start" onClick={() => form.clearErrors(FORM_ALERT_ERROR)}>
          {SHIFT_FORM_TEXTS.refreshLists}
        </Button>
      ) : null}
      <DryerField form={form} onCreate={() => setCreatingDryer(true)} />
      <PeriodField form={form} suggestion={dirtyFields.period ? null : suggestionLine(suggestion.time)} />
      <FormField
        control={form.control}
        name="date"
        label={SHIFT_FORM_TEXTS.date}
        description={SHIFT_FORM_TEXTS.dateHelp}
        render={({ field, controlProps }) => <DateInput {...controlProps} {...field} className="max-md:h-11" />}
      />
      <DetailsSection form={form} operatorName={me ? `${me.name} (você)` : ""} />
      <FormActions
        submitLabel={SHIFT_FORM_TEXTS.submit}
        pendingLabel={SHIFT_FORM_TEXTS.pending}
        submitDisabled={!canReadDryers}
        onCancel={() => router.push(SHIFTS_PATH)}
      />
      <DryerDialog
        open={creatingDryer}
        onOpenChange={setCreatingDryer}
        onSaved={(dryer: Dryer) => form.setValue("dryer_id", dryer.id, { shouldDirty: true, shouldValidate: true })}
      />
    </Form>
  );
}

export function ShiftFormPage() {
  const canCreate = useCan("drying_shift:create");
  if (!canCreate) return <ForbiddenState />;
  return (
    <div className="flex flex-col">
      <PageHeader
        title={SHIFT_FORM_TEXTS.title}
        breadcrumb={<PageBreadcrumb trail={[{ label: "Turnos", href: SHIFTS_PATH }]} current={SHIFT_FORM_TEXTS.title} />}
      />
      <ShiftCreateForm />
    </div>
  );
}
