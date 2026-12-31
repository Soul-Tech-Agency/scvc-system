"use client";

import { useQuery, useQueryClient } from "@tanstack/react-query";
import { useId, useState } from "react";
import { useController, type Control, type FieldPath, type FieldValues } from "react-hook-form";

import { FormField } from "@/components/shared/form-field";
import { HARVEST_PAGE_SIZE, HarvestSelect } from "@/components/shared/harvest-select";
import { PlantingDialog } from "@/components/shared/planting-dialog";
import { PLANTING_CLEARED_TEXT, PlantingCombobox, pickHarvestInProgress } from "@/components/shared/planting-picker";
import { TextLink } from "@/components/shared/text-link";
import { Field, FieldLabel } from "@/components/ui/field";
import { Label } from "@/components/ui/label";
import { useActiveCompany, useCan } from "@/lib/account/active-company-context";
import { todayInBrasilia } from "@/lib/period";
import { harvestListQueryOptions, type Harvest } from "@/lib/records/harvests";
import { plantingQueryOptions } from "@/lib/records/plantings";

export const PLANTING_TEXTS = {
  label: "Talhão",
  help: "Escolha o talhão se esta despesa é só dele (pulverização aérea, colheita terceirizada). Ela entra no custo do talhão, paga ou não, menos os descontos. Juros e multas não entram.",
  harvestFirst: "Escolha a safra primeiro.",
  harvest: "Safra",
  clearHarvest: "Limpar safra",
  filter: "Talhão",
  chip: "Só deste talhão",
  removed: "Talhão removido",
  clear: "Limpar talhão",
  all: "Todos",
};

export function plantingHref(id: string): string {
  return `/lavoura/plantios/${id}`;
}

export function useShowsPlanting(): boolean {
  const farm = useActiveCompany()?.company.kind === "farm";
  const canRead = useCan("field:read");
  return farm && canRead;
}

function usePlantingHarvest(value: string | null, onChange: (value: string | null) => void) {
  const canRead = useCan("field:read");
  const canReadHarvests = useCan("harvest:read");
  const [initialId] = useState(value);
  const [today] = useState(() => todayInBrasilia());
  const [chosen, setChosen] = useState<{ id: string | null } | null>(null);
  const initial = useQuery({
    ...plantingQueryOptions(initialId ?? ""),
    enabled: canRead && chosen === null && initialId !== null,
  });
  const harvests = useQuery({
    ...harvestListQueryOptions({ per_page: HARVEST_PAGE_SIZE }),
    enabled: canReadHarvests,
  });
  const [status, setStatus] = useState("");
  const inProgress = harvests.data ? (pickHarvestInProgress(harvests.data.data, today)?.id ?? null) : null;
  const harvestId = chosen ? chosen.id : initialId !== null ? (initial.data?.harvest_id ?? null) : inProgress;
  const changeHarvest = (next: string | null) => {
    if (next === harvestId) return;
    setChosen({ id: next });
    if (value !== null) {
      onChange(null);
      setStatus(PLANTING_CLEARED_TEXT);
    }
  };
  const harvest = harvests.data?.data.find((each) => each.id === harvestId) ?? null;
  const needsHarvest = harvestId === null && harvests.isSuccess && !initial.isLoading;
  return { harvestId, harvest, needsHarvest, changeHarvest, status };
}

export function PlantingField<
  TValues extends FieldValues,
  TName extends FieldPath<TValues>,
  TTransformed = TValues,
>({
  control,
  name,
  value,
  onCleared,
}: {
  control: Control<TValues, unknown, TTransformed>;
  name: TName;
  value: string | null;
  onCleared: () => void;
}) {
  const harvestFieldId = useId();
  const { harvestId, harvest, needsHarvest, changeHarvest, status } = usePlantingHarvest(value, onCleared);
  const queryClient = useQueryClient();
  const { field: controller } = useController({ control, name });
  const [addingTo, setAddingTo] = useState<Harvest | null>(null);
  return (
    <div className="grid grid-cols-1 gap-4 *:min-w-0 md:grid-cols-2">
      <Field>
        <FieldLabel htmlFor={harvestFieldId}>{PLANTING_TEXTS.harvest}</FieldLabel>
        <HarvestSelect
          id={harvestFieldId}
          value={harvestId}
          onChange={changeHarvest}
          clearLabel={PLANTING_TEXTS.clearHarvest}
        />
      </Field>
      <FormField
        control={control}
        name={name}
        label={PLANTING_TEXTS.label}
        optional
        description={needsHarvest ? PLANTING_TEXTS.harvestFirst : PLANTING_TEXTS.help}
        render={({ field, controlProps }) => (
          <PlantingCombobox
            {...controlProps}
            ref={field.ref}
            harvestId={harvestId}
            value={field.value ?? null}
            clearLabel={PLANTING_TEXTS.clear}
            onAddPlanting={harvest ? () => setAddingTo(harvest) : undefined}
            onChange={(next) => field.onChange(next)}
            onBlur={field.onBlur}
          />
        )}
      />
      <p aria-live="polite" className="sr-only">
        {status}
      </p>
      <PlantingDialog
        mode={addingTo ? { kind: "from-harvest", harvest: addingTo } : null}
        onClose={() => setAddingTo(null)}
        onSaved={(created) => {
          if (!created) return;
          queryClient.setQueryData(plantingQueryOptions(created.id).queryKey, created);
          controller.onChange(created.id);
        }}
      />
    </div>
  );
}

export function PlantingFilter({
  value,
  onChange,
}: {
  value: string | null;
  onChange: (value: string | null) => void;
}) {
  const plantingFieldId = useId();
  const { harvestId, changeHarvest, status } = usePlantingHarvest(value, onChange);
  return (
    <div className="flex flex-col gap-2">
      <HarvestSelect
        variant="filter"
        label={PLANTING_TEXTS.harvest}
        value={harvestId}
        onChange={changeHarvest}
        className="md:w-full"
      />
      <Label htmlFor={plantingFieldId} className="sr-only">
        {PLANTING_TEXTS.filter}
      </Label>
      <PlantingCombobox
        id={plantingFieldId}
        harvestId={harvestId}
        value={value}
        variant="filter"
        allLabel={PLANTING_TEXTS.all}
        onChange={(next) => onChange(next)}
        className="md:w-full"
      />
      <p aria-live="polite" className="sr-only">
        {status}
      </p>
    </div>
  );
}

export function PlantingValue({ id, name }: { id: string; name: string | null }) {
  const canRead = useCan("field:read");
  const text = name ?? PLANTING_TEXTS.removed;
  if (!canRead || name === null) return <>{text}</>;
  return <TextLink href={plantingHref(id)}>{text}</TextLink>;
}
