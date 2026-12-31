"use client";

import { useQuery } from "@tanstack/react-query";
import { useWatch, type Control } from "react-hook-form";

import { FilterField } from "@/components/shared/filter-field";
import { FilterSelect } from "@/components/shared/filter-select";
import { FormField } from "@/components/shared/form-field";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { MACHINE_PICKER_PAGE_SIZE, machineListQueryOptions } from "@/lib/records/machines";

import type { TitleFormInput, TitleFormValues } from "../schemas/title-schema";

export const MACHINE_TEXTS = {
  label: "Máquina",
  help: "Escolha a máquina se esta despesa é dela (combustível, peça, conserto). Só para consulta: o custo do talhão não muda.",
  none: "Não informar",
  all: "Todas",
  unknown: "Máquina não encontrada",
};

const NONE = "none";

export function MachineField({
  control,
  saved,
}: {
  control: Control<TitleFormInput, unknown, TitleFormValues>;
  saved: { id: string; name: string | null } | null;
}) {
  const value = useWatch({ control, name: "machine" });
  const machines = useQuery(machineListQueryOptions({ active: true, per_page: MACHINE_PICKER_PAGE_SIZE }));
  const names = new Map((machines.data?.data ?? []).map((machine) => [machine.id, machine.name]));
  if (saved && !names.has(saved.id)) names.set(saved.id, saved.name ?? MACHINE_TEXTS.unknown);
  if (value !== null && !names.has(value)) names.set(value, MACHINE_TEXTS.unknown);
  if (names.size === 0) return null;
  return (
    <div className="grid grid-cols-1 gap-4 *:min-w-0 md:grid-cols-2">
      <FormField
        control={control}
        name="machine"
        label={MACHINE_TEXTS.label}
        optional
        description={MACHINE_TEXTS.help}
        render={({ field, controlProps }) => (
          <Select value={field.value ?? NONE} onValueChange={(next) => field.onChange(next === NONE ? null : next)}>
            <SelectTrigger {...controlProps} ref={field.ref} className="w-full max-md:h-11">
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              <SelectItem value={NONE}>{MACHINE_TEXTS.none}</SelectItem>
              {[...names].map(([id, name]) => (
                <SelectItem key={id} value={id}>
                  {name}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
        )}
      />
    </div>
  );
}

export function MachineFilter({
  value,
  onChange,
}: {
  value: string | null;
  onChange: (value: string | null) => void;
}) {
  const machines = useQuery(machineListQueryOptions({ per_page: MACHINE_PICKER_PAGE_SIZE }));
  const options = (machines.data?.data ?? []).map((machine) => ({ value: machine.id, label: machine.name }));
  if (options.length === 0) return null;
  return (
    <FilterField kind="select">
      <FilterSelect
        label={MACHINE_TEXTS.label}
        allLabel={MACHINE_TEXTS.all}
        options={options}
        value={value}
        onChange={onChange}
      />
    </FilterField>
  );
}
