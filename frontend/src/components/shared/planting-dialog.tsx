"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { CircleAlert, Info, TriangleAlert } from "lucide-react";
import { useState, type FormEvent } from "react";
import { useForm, useWatch } from "react-hook-form";

import { AreaInput } from "@/components/shared/area-input";
import { CANCEL_LABEL } from "@/components/shared/confirm-dialog";
import { DateInput } from "@/components/shared/date-input";
import { Form } from "@/components/shared/form";
import { FormField } from "@/components/shared/form-field";
import { HARVESTS_NO_PERMISSION, HarvestSelect } from "@/components/shared/harvest-select";
import { FieldCombobox } from "@/components/shared/field-combobox";
import { PLANTINGS_NO_PERMISSION, pickHarvestInProgress } from "@/components/shared/planting-picker";
import { SubmitButton } from "@/components/shared/submit-button";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { Skeleton } from "@/components/ui/skeleton";
import { useCan } from "@/lib/account/active-company-context";
import { NETWORK_ERROR_MESSAGE, isApiError } from "@/lib/api/api-error";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { formatCalendarPeriod } from "@/lib/formatters";
import { notify } from "@/lib/notify";
import {
  CULTIVAR_MAX_LENGTH,
  plantingFormSchema,
  type PlantingFormInput,
  type PlantingFormValues,
} from "@/lib/planting-form-schema";
import { sharedAreaM2 } from "@/lib/planting-overlap";
import { todayInBrasilia } from "@/lib/period";
import { cropLabel } from "@/lib/product-categories";
import { fieldKeys, type Field } from "@/lib/records/fields";
import { harvestKeys, seasonLabel, type Harvest } from "@/lib/records/harvests";
import { useRegisterPlanting, useUpdatePlanting } from "@/lib/records/planting-mutations";
import {
  PLANTING_PICKER_PAGE_SIZE,
  REMOVED_FIELD_LABEL,
  REMOVED_HARVEST_LABEL,
  plantingKeys,
  plantingListQueryOptions,
  plantingQueryOptions,
  type Planting,
} from "@/lib/records/plantings";
import { formatArea } from "@/lib/units";
import { useReturnFocus } from "@/lib/use-return-focus";


export const PLANTING_DIALOG_TEXTS = {
  add: "Adicionar plantio",
  edit: "Editar plantio",
  adding: "Adicionando…",
  saving: "Salvando…",
  added: "Plantio adicionado.",
  saved: "Alterações salvas.",
  areaHelp: "Começa com a área do talhão. Diminua se plantou só uma parte.",
  cultivarPlaceholder: "Exemplo: Brasmax Desafio",
  taken: "Já tem plantio",
  editNote: "O talhão e a safra não podem ser trocados. Para isso, remova o plantio e adicione outro.",
  refresh: "Atualizar listas",
  oneHarvestEach: "Cada cultura tem a própria safra. Para duas culturas no mesmo talhão, adicione um plantio em cada safra.",
  overArea: (together: string, fieldArea: string) =>
    `As culturas deste talhão somam ${together} no mesmo período, mais que a área dele (${fieldArea}). Se uma vem depois da outra, pode salvar.`,
};

export type PlantingDialogMode =
  | { kind: "from-field"; field: Pick<Field, "id" | "name" | "property_name" | "area_m2">; takenHarvests: readonly string[] }
  | { kind: "from-harvest"; harvest: Harvest }
  | { kind: "edit"; planting: Planting; fieldArea: number | null | undefined };

export function cropLine(source: { crop: string | null; season: string | null }): string | null {
  return [source.crop ? cropLabel(source.crop) : null, seasonLabel(source.season)].filter(Boolean).join(" · ") || null;
}

function stopOuterSubmit(event: FormEvent) {
  event.stopPropagation();
}

function editDefaults(planting: Planting, fieldArea: number | null | undefined): PlantingFormInput {
  return {
    harvest: planting.harvest_id,
    field: planting.field_id,
    fieldArea: fieldArea ?? null,
    area: planting.planted_area_m2,
    plantedOn: planting.planted_on ?? "",
    cultivar: planting.cultivar ?? "",
  };
}

function defaultsOf(mode: PlantingDialogMode): PlantingFormInput {
  if (mode.kind === "edit") return editDefaults(mode.planting, mode.fieldArea);
  if (mode.kind === "from-field") {
    return { harvest: null, field: mode.field.id, fieldArea: mode.field.area_m2, area: mode.field.area_m2, plantedOn: "", cultivar: "" };
  }
  return { harvest: mode.harvest.id, field: null, fieldArea: null, area: null, plantedOn: "", cultivar: "" };
}

function description(mode: PlantingDialogMode): string {
  if (mode.kind === "edit") return `${mode.planting.field_name ?? REMOVED_FIELD_LABEL} em ${mode.planting.harvest_name ?? REMOVED_HARVEST_LABEL}`;
  if (mode.kind === "from-field") {
    return [mode.field.name, mode.field.property_name, formatArea(mode.field.area_m2, "hectare")].filter(Boolean).join(" · ");
  }
  return `${mode.harvest.name} · ${formatCalendarPeriod(mode.harvest.starts_on, mode.harvest.ends_on)}`;
}

function OverAreaWarning({
  planting,
  fieldId,
  fieldArea,
  harvest,
  area,
}: {
  planting: Planting | null;
  fieldId: string | null;
  fieldArea: number | null;
  harvest: Pick<Harvest, "id" | "starts_on" | "ends_on"> | null;
  area: PlantingFormInput["area"];
}) {
  const canRead = useCan("field:read");
  const plantings = useQuery({
    ...plantingListQueryOptions({ field_id: fieldId ?? "", per_page: PLANTING_PICKER_PAGE_SIZE }),
    enabled: canRead && fieldId !== null,
  });
  const dates = planting ?? harvest;
  if (!plantings.data || !dates || fieldArea === null || typeof area !== "number" || area > fieldArea) return null;
  const harvestId = planting ? planting.harvest_id : harvest?.id;
  const others = plantings.data.data.filter((each) => each.field_id === fieldId && each.harvest_id !== harvestId);
  const together = sharedAreaM2(
    { starts_on: dates.starts_on, ends_on: dates.ends_on, planted_area_m2: area },
    others,
  );
  if (together <= fieldArea) return null;
  return (
    <Alert variant="warning" role="status">
      <TriangleAlert aria-hidden="true" />
      <AlertDescription>
        {PLANTING_DIALOG_TEXTS.overArea(
          formatArea(together, "alqueire_paulista"),
          formatArea(fieldArea, "alqueire_paulista"),
        )}
      </AlertDescription>
    </Alert>
  );
}

function PlantingForm({
  mode,
  onDone,
  onCancel,
}: {
  mode: PlantingDialogMode;
  onDone: (planting: Planting | null) => void;
  onCancel: () => void;
}) {
  const queryClient = useQueryClient();
  const canReadHarvests = useCan("harvest:read");
  const canReadFields = useCan("field:read");
  const register = useRegisterPlanting();
  const update = useUpdatePlanting();
  const [today] = useState(() => todayInBrasilia());
  const [alert, setAlert] = useState<{ message: string; refresh: boolean } | null>(null);
  const [areaTyped, setAreaTyped] = useState(mode.kind === "edit");
  const [chosenHarvest, setChosenHarvest] = useState<Harvest | null>(mode.kind === "from-harvest" ? mode.harvest : null);
  const [current, setCurrent] = useState<Planting | null>(mode.kind === "edit" ? mode.planting : null);
  const form = useForm<PlantingFormInput, unknown, PlantingFormValues>({
    resolver: zodResolver(plantingFormSchema),
    mode: "onTouched",
    defaultValues: defaultsOf(mode),
  });
  const [harvestId, fieldId, fieldArea, area] = useWatch({
    control: form.control,
    name: ["harvest", "field", "fieldArea", "area"],
  });
  const blockers = [
    ...(mode.kind === "from-field" && !canReadHarvests ? [HARVESTS_NO_PERMISSION] : []),
    ...(mode.kind === "from-harvest" && !canReadFields ? [PLANTINGS_NO_PERMISSION] : []),
  ];
  const isEdit = mode.kind === "edit";
  const apiErrors: ApiErrorOptions<PlantingFormInput> = {
    fields: { harvest_id: "harvest", field_id: "field", planted_area_m2: "area", planted_on: "plantedOn", cultivar: "cultivar" },
    codes: {
      planting_exists: mode.kind === "from-field" ? "harvest" : "field",
      field_removed: "none",
      not_found: "none",
      conflict: isEdit ? "none" : "toast",
    },
  };

  const onSubmit = async (values: PlantingFormValues) => {
    setAlert(null);
    try {
      if (mode.kind === "edit") {
        const planting = current ?? mode.planting;
        const saved = await update.mutateAsync({
          id: planting.id,
          body: {
            ...(values.planted_area_m2 !== planting.planted_area_m2 ? { planted_area_m2: values.planted_area_m2 } : {}),
            ...(values.planted_on !== planting.planted_on ? { planted_on: values.planted_on } : {}),
            ...(values.cultivar !== planting.cultivar ? { cultivar: values.cultivar } : {}),
          },
        });
        notify.success(PLANTING_DIALOG_TEXTS.saved);
        onDone(saved);
        return;
      }
      const created = await register.mutateAsync({
        harvest_id: values.harvest_id,
        field_id: values.field_id,
        planted_area_m2: values.planted_area_m2,
        ...(values.planted_on ? { planted_on: values.planted_on } : {}),
        ...(values.cultivar ? { cultivar: values.cultivar } : {}),
      });
      notify.success(PLANTING_DIALOG_TEXTS.added);
      onDone(created);
    } catch (error) {
      if (isApiError(error)) {
        if (error.code === "field_removed") setAlert({ message: error.message, refresh: false });
        if (error.status === 404 && !error.field) setAlert({ message: error.message, refresh: true });
        if (error.code === "conflict" && isEdit) setAlert({ message: error.message, refresh: true });
      }
      throw error;
    }
  };

  const refresh = async () => {
    setAlert(null);
    if (mode.kind === "edit") {
      try {
        await queryClient.invalidateQueries({ queryKey: plantingKeys.all });
        const fresh = await queryClient.fetchQuery(plantingQueryOptions(mode.planting.id));
        setCurrent(fresh);
        form.reset(editDefaults(fresh, mode.fieldArea));
      } catch (error) {
        notify.error(isApiError(error) ? error.message : NETWORK_ERROR_MESSAGE);
      }
      return;
    }
    void queryClient.invalidateQueries({ queryKey: harvestKeys.all });
    void queryClient.invalidateQueries({ queryKey: fieldKeys.all });
  };

  const crop = chosenHarvest ? cropLine(chosenHarvest) : null;
  const takenHarvests = mode.kind === "from-field" ? mode.takenHarvests : [];

  return (
    <Form form={form} onSubmit={onSubmit} apiErrors={apiErrors} warnOnLeave={false} className="gap-4">
      {alert ? (
        <Alert variant="destructive">
          <CircleAlert aria-hidden="true" />
          <AlertDescription className="flex flex-col items-start gap-2">
            <p>{alert.message}</p>
            {alert.refresh ? (
              <Button type="button" variant="outline" className="text-foreground" onClick={() => void refresh()}>
                {isEdit ? "Atualizar" : PLANTING_DIALOG_TEXTS.refresh}
              </Button>
            ) : null}
          </AlertDescription>
        </Alert>
      ) : null}
      {blockers.length > 0 ? (
        <Alert variant="info" role="status">
          <Info aria-hidden="true" />
          <AlertDescription>{blockers.join(" ")}</AlertDescription>
        </Alert>
      ) : null}
      {mode.kind === "from-field" ? (
        <div className="flex flex-col gap-1">
          <FormField
            control={form.control}
            name="harvest"
            label="Safra"
            render={({ field, controlProps }) => (
              <HarvestSelect
                {...controlProps}
                ref={field.ref}
                required
                value={field.value}
                pickDefault={(harvests) => pickHarvestInProgress(harvests, today)}
                isOptionDisabled={(value) => takenHarvests.includes(value)}
                optionNote={(value) => (takenHarvests.includes(value) ? PLANTING_DIALOG_TEXTS.taken : null)}
                onChange={(next, harvest) => {
                  setChosenHarvest(harvest);
                  field.onChange(next);
                }}
                onBlur={field.onBlur}
              />
            )}
          />
          {crop && harvestId ? <p className="text-sm text-muted-foreground">{crop}</p> : null}
        </div>
      ) : null}
      {mode.kind === "from-harvest" ? (
        <FormField
          control={form.control}
          name="field"
          label="Talhão"
          render={({ field, controlProps }) => (
            <FieldCombobox
              {...controlProps}
              ref={field.ref}
              value={field.value}
              onChange={(next, chosen) => {
                form.setValue("fieldArea", chosen?.area_m2 ?? null);
                if (!areaTyped) form.setValue("area", chosen?.area_m2 ?? null);
                field.onChange(next);
              }}
              onBlur={field.onBlur}
            />
          )}
        />
      ) : null}
      <FormField
        control={form.control}
        name="area"
        label="Área plantada"
        description={isEdit ? undefined : PLANTING_DIALOG_TEXTS.areaHelp}
        render={({ field, controlProps }) => (
          <AreaInput
            {...controlProps}
            ref={field.ref}
            name={field.name}
            value={field.value}
            onChange={(next) => {
              setAreaTyped(true);
              field.onChange(next);
            }}
            onBlur={field.onBlur}
          />
        )}
      />
      <OverAreaWarning
        planting={mode.kind === "edit" ? mode.planting : null}
        fieldId={fieldId}
        fieldArea={fieldArea}
        harvest={chosenHarvest}
        area={area}
      />
      <FormField
        control={form.control}
        name="plantedOn"
        label="Data do plantio"
        optional
        render={({ field, controlProps }) => (
          <DateInput {...controlProps} ref={field.ref} name={field.name} value={field.value} onChange={field.onChange} onBlur={field.onBlur} />
        )}
      />
      <FormField
        control={form.control}
        name="cultivar"
        label="Cultivar"
        optional
        render={({ field, controlProps }) => (
          <Input
            {...controlProps}
            {...field}
            autoComplete="off"
            maxLength={CULTIVAR_MAX_LENGTH}
            placeholder={PLANTING_DIALOG_TEXTS.cultivarPlaceholder}
          />
        )}
      />
      <DialogFooter>
        <Button type="button" variant="outline" onClick={onCancel}>
          {CANCEL_LABEL}
        </Button>
        <SubmitButton disabled={blockers.length > 0} pendingLabel={isEdit ? PLANTING_DIALOG_TEXTS.saving : PLANTING_DIALOG_TEXTS.adding}>
          {isEdit ? "Salvar" : PLANTING_DIALOG_TEXTS.add}
        </SubmitButton>
      </DialogFooter>
    </Form>
  );
}

export function PlantingDialog({
  mode,
  onClose,
  onSaved,
}: {
  mode: PlantingDialogMode | null;
  onClose: () => void;
  onSaved?: (planting: Planting | null) => void;
}) {
  const returnFocus = useReturnFocus();
  const loading = mode?.kind === "edit" && mode.fieldArea === undefined;
  return (
    <Dialog
      open={mode !== null}
      onOpenChange={(open) => {
        if (!open) onClose();
      }}
    >
      <DialogContent
        className="sm:max-w-lg"
        onOpenAutoFocus={returnFocus.onOpenAutoFocus}
        onCloseAutoFocus={returnFocus.onCloseAutoFocus}
        onSubmit={stopOuterSubmit}
      >
        {mode ? (
          <>
            <DialogHeader>
              <DialogTitle>{mode.kind === "edit" ? PLANTING_DIALOG_TEXTS.edit : PLANTING_DIALOG_TEXTS.add}</DialogTitle>
              <DialogDescription asChild>
                <div>
                  {loading ? <Skeleton data-testid="planting-dialog-skeleton" className="h-4 w-48" /> : description(mode)}
                  {mode.kind === "edit" ? (
                    <span className="mt-1 block">{PLANTING_DIALOG_TEXTS.editNote}</span>
                  ) : (
                    <span className="mt-1 block">{PLANTING_DIALOG_TEXTS.oneHarvestEach}</span>
                  )}
                </div>
              </DialogDescription>
            </DialogHeader>
            {loading ? null : <PlantingForm
              mode={mode}
              onCancel={onClose}
              onDone={(planting) => {
                onSaved?.(planting);
                onClose();
              }}
            />}
          </>
        ) : null}
      </DialogContent>
    </Dialog>
  );
}
