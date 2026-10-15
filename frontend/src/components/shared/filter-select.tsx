"use client";

import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import { cn } from "@/lib/utils";

export const ALL_LABEL = "Todos";

const ALL_VALUE = "__todos__";

export type FilterOption = { value: string; label: string };

export type FilterSelectProps = {
  label: string;
  value: string | null;
  onChange: (value: string | null) => void;
  options: readonly FilterOption[];
  allLabel?: string;
  allOptionLabel?: string;
  className?: string;
};

export function FilterSelect({
  label,
  value,
  onChange,
  options,
  allLabel = ALL_LABEL,
  allOptionLabel = allLabel,
  className,
}: FilterSelectProps) {
  const selected = options.find((option) => option.value === value);
  const text = `${label}: ${selected?.label ?? allLabel}`;
  return (
    <Select
      value={selected ? selected.value : ALL_VALUE}
      onValueChange={(next) => onChange(next === ALL_VALUE ? null : next)}
    >
      <SelectTrigger aria-label={text} className={cn("w-full md:w-auto", className)}>
        <SelectValue>{text}</SelectValue>
      </SelectTrigger>
      <SelectContent position="popper" align="start">
        <SelectItem value={ALL_VALUE}>{allOptionLabel}</SelectItem>
        {options.map((option) => (
          <SelectItem key={option.value} value={option.value}>
            {option.label}
          </SelectItem>
        ))}
      </SelectContent>
    </Select>
  );
}
