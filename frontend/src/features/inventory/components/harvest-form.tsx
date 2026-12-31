"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useQueryClient } from "@tanstack/react-query";
import Link from "next/link";
import { useRouter } from "next/navigation";
import { useEffect, useId, useRef, useState } from "react";
import {
  Controller,
  useForm,
  useFormContext,
  useFormState,
  type Control,
  type FieldValues,
  type Path,
  type UseFormReturn,
} from "react-hook-form";

import { DateInput } from "@/components/shared/date-input";
import { DocumentTitle } from "@/components/shared/document-title";
import { ErrorAlert } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { Form } from "@/components/shared/form";
import { FormActions } from "@/components/shared/form-actions";
import { FieldErrorMessage, FormField } from "@/components/shared/form-field";
import { LabeledValue, LabeledValueList } from "@/components/shared/labeled-value";
import { NotFoundState } from "@/components/shared/not-found-state";
import { PageBreadcrumb } from "@/components/shared/page-breadcrumb";
import { PageHeader } from "@/components/shared/page-header";
import { OptionCombobox } from "@/components/shared/option-combobox";
import { Button } from "@/components/ui/button";
import { Field, FieldDescription, FieldLabel, FieldLegend, FieldSet } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { useCan } from "@/lib/account/active-company-context";
import { errorMessage, isApiError } from "@/lib/api/api-error";
import { sayReadError } from "@/lib/api/say-read-error";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { formatCalendarDate } from "@/lib/formatters";
import { notify } from "@/lib/notify";
import { CROPS, cropLabel } from "@/lib/product-categories";
import { harvestQueryOptions, type Harvest } from "@/lib/records/harvests";
import { isCalendarDate } from "@/lib/validators";

import { useHarvestClosingEntry } from "../api/harvest-closings";
import { useHarvest, useRegisterHarvest, useUpdateHarvest } from "../api/harvests";
import { HARVEST_SEASON_TEXTS, harvestSeasonText, optionCountText } from "../lib/labels";
import { isForbidden, isNotFound } from "../lib/page-errors";
import { useFocusAfterSubmit } from "../lib/use-focus-after-submit";
import { harvestNameSuggestion } from "../lib/stock-math";
import {
  NO_SEASON,
  harvestCreateSchema,
  seasonInput,
  harvestUpdateSchema,
  type HarvestCreateInput,
  type HarvestCreateValues,
  type HarvestUpdateInput,
  type HarvestUpdateValues,
} from "../schemas/harvest-schema";
import { BlocksSkeleton, ConflictAlert, ReadOnlyNotice, TitleSkeleton } from "./detail-parts";
import { HARVEST_CLOSING_ENTRY_TEXTS, HarvestClosingNotice } from "./harvest-closing-notice";
import { RadioField } from "@/components/shared/radio-field";
import { RemoveHarvestDialog } from "./remove-dialogs";

const LIST_PATH = "/estoque/safras";
const TRAIL = [{ label: "Safras", href: LIST_PATH }] as const;
const NAME_HELP = "Como a safra aparece nas listas e nos movimentos.";
const OVERLAP_HELP =
  "Safras da mesma cultura e do mesmo tipo não podem se sobrepor. Culturas ou tipos diferentes podem.";
const SEASON_LEGEND = "Tipo da safra (opcional)";
const SEASON_HELP = "Use quando a mesma cultura tem mais de uma safra no ano, como o milho.";
const SEASON_OPTIONS = [
  { value: NO_SEASON, label: "Sem tipo" },
  ...Object.entries(HARVEST_SEASON_TEXTS).map(([value, { label }]) => ({ value, label })),
];
const DATES_KEEP_STOCK = "Mudar as datas não move o estoque que já está na safra.";
const OVERLAP = "harvest_overlap";

const CROP_OPTIONS = CROPS.map(({ value, label }) => ({ value, label }));

type PeriodValues = FieldValues & { starts_on: string; ends_on: string };

function PeriodFields<TFieldValues extends PeriodValues, TTransformed>({
  control,
  help,
  onChanged,
}: {
  control: Control<TFieldValues, unknown, TTransformed>;
  help: string;
  onChanged?: () => void;
}) {
  const id = useId();
  const { clearErrors } = useFormContext<TFieldValues>();
  const { errors } = useFormState({ control, name: ["starts_on", "ends_on"] as Path<TFieldValues>[] });
  const startError = errors.starts_on;
  const endError = errors.ends_on;
  const messageOf = (error: unknown): string | null =>
    typeof error === "object" && error !== null && "message" in error && typeof error.message === "string"
      ? error.message
      : null;
  const typeOf = (error: unknown): unknown =>
    typeof error === "object" && error !== null && "type" in error ? error.type : null;
  const overlap =
    typeOf(startError) === OVERLAP
      ? messageOf(startError)
      : typeOf(endError) === OVERLAP
        ? messageOf(endError)
        : null;
  const messages = {
    starts_on: overlap ? null : messageOf(startError),
    ends_on: overlap ? null : messageOf(endError),
  };
  const ids = { help: `${id}-help`, overlap: `${id}-overlap` };

  const dateField = (name: "starts_on" | "ends_on", label: string, calendarLabel: string) => {
    const fieldId = `${id}-${name}`;
    const errorId = `${fieldId}-error`;
    const message = messages[name];
    const invalid = Boolean(overlap || message);
    const describedBy = [overlap ? ids.overlap : null, message ? errorId : null, ids.help]
      .filter(Boolean)
      .join(" ");
    return (
      <Controller
        control={control}
        name={name as Path<TFieldValues>}
        render={({ field }) => (
          <Field data-invalid={invalid || undefined}>
            <FieldLabel htmlFor={fieldId}>{label}</FieldLabel>
            <DateInput
              id={fieldId}
              ref={field.ref}
              name={field.name}
              value={typeof field.value === "string" ? field.value : ""}
              onChange={(value) => {
                if (overlap) clearErrors(["starts_on", "ends_on"] as Path<TFieldValues>[]);
                field.onChange(value);
                onChanged?.();
              }}
              onBlur={field.onBlur}
              aria-invalid={invalid || undefined}
              aria-describedby={describedBy}
              aria-required
              calendarLabel={calendarLabel}
            />
            {message ? <FieldErrorMessage id={errorId} message={message} /> : null}
          </Field>
        )}
      />
    );
  };

  return (
    <FieldSet data-invalid={overlap ? true : undefined} className="gap-0">
      <FieldLegend variant="label">Período da safra</FieldLegend>
      <div className="grid gap-4 md:grid-cols-2">
        {dateField("starts_on", "Início", "Escolher a data de início")}
        {dateField("ends_on", "Fim", "Escolher a data final")}
      </div>
      {overlap ? (
        <div className="mt-2">
          <FieldErrorMessage id={ids.overlap} message={overlap} />
        </div>
      ) : null}
      <FieldDescription id={ids.help} className="mt-2">
        {help}
      </FieldDescription>
    </FieldSet>
  );
}

function catchOverlap<TFieldValues extends PeriodValues, TTransformed>(
  form: UseFormReturn<TFieldValues, unknown, TTransformed>,
  error: unknown,
  focusLater: (focus: () => void) => void,
): void {
  if (!isApiError(error) || error.code !== OVERLAP) return;
  const start = "starts_on" as Path<TFieldValues>;
  form.setError("ends_on" as Path<TFieldValues>, { type: OVERLAP, message: error.message });
  form.setError(start, { type: OVERLAP, message: error.message });
  focusLater(() => form.setFocus(start));
}

const CREATE_ERRORS: ApiErrorOptions<HarvestCreateInput> = {
  codes: { harvest_name_in_use: "name", harvest_overlap: "none", conflict: "alert" },
};

const UPDATE_ERRORS: ApiErrorOptions<HarvestUpdateInput> = {
  codes: { harvest_name_in_use: "name", harvest_overlap: "none", conflict: "none" },
};

function suggestionOf(
  crop: string | null,
  season: string | undefined,
  startsOn: string,
  endsOn: string,
): string | null {
  if (!crop || !isCalendarDate(startsOn) || !isCalendarDate(endsOn)) return null;
  const word = season ? HARVEST_SEASON_TEXTS[season]?.word : undefined;
  return harvestNameSuggestion(cropLabel(crop), startsOn, endsOn, word);
}

function SeasonField<TFieldValues extends FieldValues & { season?: string }, TTransformed>({
  control,
  onChanged,
}: {
  control: Control<TFieldValues, unknown, TTransformed>;
  onChanged?: () => void;
}) {
  return (
    <RadioField
      control={control}
      name={"season" as Path<TFieldValues>}
      legend={SEASON_LEGEND}
      options={SEASON_OPTIONS}
      description={SEASON_HELP}
      onValueChange={onChanged}
      className="md:flex md:flex-wrap"
    />
  );
}

function HarvestCreateForm() {
  const router = useRouter();
  const register = useRegisterHarvest();
  const nameTyped = useRef(false);
  const [announcement, setAnnouncement] = useState("");
  const form = useForm<HarvestCreateInput, unknown, HarvestCreateValues>({
    resolver: zodResolver(harvestCreateSchema),
    mode: "onTouched",
    defaultValues: { crop: null, season: NO_SEASON, starts_on: "", ends_on: "", name: "" },
  });
  const focusLater = useFocusAfterSubmit(form.control);

  useEffect(() => {
    form.setFocus("crop");
  }, [form]);

  const suggest = () => {
    if (nameTyped.current) return;
    const current = form.getValues();
    const suggestion = suggestionOf(current.crop, current.season, current.starts_on, current.ends_on);
    if (suggestion !== null && suggestion !== current.name) {
      form.setValue("name", suggestion, { shouldDirty: true });
      setAnnouncement(`Nome sugerido: ${suggestion}.`);
    }
  };

  const onSubmit = async (values: HarvestCreateValues) => {
    try {
      await register.mutateAsync(values);
    } catch (error) {
      catchOverlap(form, error, focusLater);
      throw error;
    }
    notify.success("Safra cadastrada.");
    router.push(LIST_PATH);
  };

  return (
    <div className="mx-auto w-full max-w-2xl">
      <PageHeader title="Nova safra" breadcrumb={<PageBreadcrumb trail={TRAIL} current="Nova safra" />} />
      <Form form={form} onSubmit={onSubmit} apiErrors={CREATE_ERRORS} className="gap-4">
        <FormField
          control={form.control}
          name="crop"
          label="Cultura"
          render={({ field, controlProps }) => (
            <OptionCombobox
              {...controlProps}
              ref={field.ref}
              value={field.value}
              onChange={(next) => {
                field.onChange(next);
                suggest();
              }}
              onBlur={field.onBlur}
              options={CROP_OPTIONS}
              placeholder="Escolha a cultura"
              searchLabel="Buscar cultura"
              emptyText="Nenhuma cultura encontrada."
              countText={optionCountText("cultura", "culturas")}
            />
          )}
        />
        <SeasonField control={form.control} onChanged={suggest} />
        <PeriodFields control={form.control} help={OVERLAP_HELP} onChanged={suggest} />
        <FormField
          control={form.control}
          name="name"
          label="Nome"
          description={NAME_HELP}
          render={({ field, controlProps }) => (
            <Input
              {...controlProps}
              {...field}
              autoComplete="off"
              onChange={(event) => {
                nameTyped.current = true;
                field.onChange(event);
              }}
            />
          )}
        />
        <p role="status" className="sr-only">
          {announcement}
        </p>
        <p className="text-sm text-muted-foreground">A cultura não poderá ser alterada depois.</p>
        <FormActions
          submitLabel="Cadastrar safra"
          pendingLabel="Cadastrando…"
          onCancel={() => router.push(LIST_PATH)}
        />
      </Form>
    </div>
  );
}

function HarvestUpdateForm({ harvest }: { harvest: Harvest }) {
  const router = useRouter();
  const queryClient = useQueryClient();
  const update = useUpdateHarvest(harvest.id);
  const [conflict, setConflict] = useState<string | null>(null);
  const form = useForm<HarvestUpdateInput, unknown, HarvestUpdateValues>({
    resolver: zodResolver(harvestUpdateSchema),
    mode: "onTouched",
    defaultValues: {
      name: harvest.name,
      season: seasonInput(harvest.season),
      starts_on: harvest.starts_on,
      ends_on: harvest.ends_on,
    },
  });
  const focusLater = useFocusAfterSubmit(form.control);

  const onSubmit = async (values: HarvestUpdateValues) => {
    setConflict(null);
    const current = form.formState.defaultValues;
    const changed = {
      ...(values.name !== current?.name ? { name: values.name } : {}),
      ...((values.season ?? NO_SEASON) !== current?.season ? { season: values.season } : {}),
      ...(values.starts_on !== current?.starts_on ? { starts_on: values.starts_on } : {}),
      ...(values.ends_on !== current?.ends_on ? { ends_on: values.ends_on } : {}),
    };
    try {
      await update.mutateAsync(changed);
    } catch (error) {
      if (isApiError(error) && error.code === "conflict") setConflict(error.message);
      catchOverlap(form, error, focusLater);
      throw error;
    }
    notify.success("Alterações salvas.");
    router.push(LIST_PATH);
  };

  const refresh = async () => {
    const fresh = await queryClient.fetchQuery({ ...harvestQueryOptions(harvest.id), staleTime: 0 }).catch(sayReadError);
    if (!fresh) return;
    form.reset({
      name: fresh.name,
      season: seasonInput(fresh.season),
      starts_on: fresh.starts_on,
      ends_on: fresh.ends_on,
    });
    setConflict(null);
  };

  return (
    <Form form={form} onSubmit={onSubmit} apiErrors={UPDATE_ERRORS} className="gap-4">
      {conflict ? <ConflictAlert message={conflict} onRefresh={() => void refresh()} /> : null}
      <LabeledValueList>
        <LabeledValue label="Cultura" value={cropLabel(harvest.crop)} />
      </LabeledValueList>
      <p className="text-sm text-muted-foreground">A cultura não pode ser alterada.</p>
      <SeasonField control={form.control} />
      <PeriodFields control={form.control} help={`${OVERLAP_HELP} ${DATES_KEEP_STOCK}`} />
      <FormField
        control={form.control}
        name="name"
        label="Nome"
        description={NAME_HELP}
        render={({ field, controlProps }) => <Input {...controlProps} {...field} autoComplete="off" />}
      />
      <FormActions submitLabel="Salvar" pendingLabel="Salvando…" onCancel={() => router.push(LIST_PATH)} />
    </Form>
  );
}

function HarvestReadOnly({ harvest }: { harvest: Harvest }) {
  const router = useRouter();
  return (
    <div className="flex flex-col gap-4">
      <ReadOnlyNotice />
      <LabeledValueList>
        <LabeledValue label="Nome" value={harvest.name} />
        <LabeledValue label="Cultura" value={cropLabel(harvest.crop)} />
        <LabeledValue label="Tipo da safra" value={harvestSeasonText(harvest.season)} />
        <LabeledValue
          label="Início"
          value={<span className="tabular-nums">{formatCalendarDate(harvest.starts_on)}</span>}
        />
        <LabeledValue
          label="Fim"
          value={<span className="tabular-nums">{formatCalendarDate(harvest.ends_on)}</span>}
        />
      </LabeledValueList>
      <div className="flex md:justify-end">
        <Button
          type="button"
          variant="outline"
          className="max-md:w-full"
          onClick={() => router.push(LIST_PATH)}
        >
          Voltar
        </Button>
      </div>
    </div>
  );
}

function HarvestEdit({ id }: { id: string }) {
  const router = useRouter();
  const harvest = useHarvest(id);
  const { closing, reopened, closeHref } = useHarvestClosingEntry(id);
  const canUpdate = useCan("harvest:update");
  const canDelete = useCan("harvest:delete");
  const [confirming, setConfirming] = useState(false);

  if (harvest.isPending) {
    return (
      <div className="mx-auto w-full max-w-2xl">
        <div className="pb-3">
          <PageBreadcrumb trail={TRAIL} current="Safra" />
        </div>
        <TitleSkeleton />
        <BlocksSkeleton />
      </div>
    );
  }
  if (harvest.isLoadingError && isForbidden(harvest.error)) return <ForbiddenState />;
  if (harvest.isLoadingError && isNotFound(harvest.error)) return <NotFoundState listName="safras" listHref={LIST_PATH} />;
  if (!harvest.data) {
    return (
      <div className="mx-auto w-full max-w-2xl">
        <PageHeader title="Safra" breadcrumb={<PageBreadcrumb trail={TRAIL} current="Safra" />} />
        <ErrorAlert message={errorMessage(harvest.error)} onRetry={() => void harvest.refetch()} />
      </div>
    );
  }

  const data = harvest.data;
  const leave = () => router.push(LIST_PATH);
  return (
    <div className="mx-auto w-full max-w-2xl">
      <DocumentTitle title={data.name} />
      <PageHeader
        title={data.name}
        breadcrumb={<PageBreadcrumb trail={TRAIL} current={data.name} />}
        actions={
          canDelete ? (
            <Button
              type="button"
              variant="outline"
              className="border-destructive text-destructive hover:text-destructive max-sm:w-full"
              onClick={() => setConfirming(true)}
            >
              Remover safra
            </Button>
          ) : null
        }
        primaryAction={
          closeHref ? (
            <Button asChild variant="outline" className="max-sm:w-full">
              <Link href={closeHref}>{HARVEST_CLOSING_ENTRY_TEXTS.close}</Link>
            </Button>
          ) : undefined
        }
      />
      <HarvestClosingNotice closing={closing} reopened={reopened} />
      {canUpdate ? <HarvestUpdateForm harvest={data} /> : <HarvestReadOnly harvest={data} />}
      <RemoveHarvestDialog
        target={data}
        open={confirming}
        onOpenChange={setConfirming}
        onRemoved={leave}
        onGone={leave}
      />
    </div>
  );
}

export function HarvestCreatePage() {
  const canCreate = useCan("harvest:create");
  return canCreate ? <HarvestCreateForm /> : <ForbiddenState />;
}

export function HarvestEditPage({ id }: { id: string }) {
  const canRead = useCan("harvest:read");
  return canRead ? <HarvestEdit id={id} /> : <ForbiddenState />;
}
