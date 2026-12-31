"use client";

import { useContext, useId, type ReactNode } from "react";

import { FilterBarContext, narrowedTo, useFilterOnPaper } from "@/components/shared/filter-bar";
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
  disabled?: boolean;
  description?: ReactNode;
  className?: string;
  active?: boolean;
};

export function FilterSelect({
  label,
  value,
  onChange,
  options,
  allLabel = ALL_LABEL,
  allOptionLabel = allLabel,
  disabled,
  description,
  className,
  active,
}: FilterSelectProps) {
  const descriptionId = useId();
  const { surface } = useContext(FilterBarContext);
  const selected = options.find((option) => option.value === value);
  useFilterOnPaper(label, narrowedTo(selected?.label ?? null, allLabel));
  const text = `${label}: ${selected?.label ?? allLabel}`;
  const select = (
    <Select
      value={selected ? selected.value : ALL_VALUE}
      onValueChange={(next) => onChange(next === ALL_VALUE ? null : next)}
      disabled={disabled}
    >
      <SelectTrigger
        aria-label={text}
        data-active={active ?? selected !== undefined}
        aria-describedby={description ? descriptionId : undefined}
        className={cn("w-full md:w-auto", className)}
      >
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
  if (!description) return select;
  return (
    <div className={cn("flex flex-col gap-1", surface !== "popover" && "md:flex-row md:items-center md:gap-2")}>
      {select}
      <p id={descriptionId} className="text-sm text-muted-foreground">
        {description}
      </p>
    </div>
  );
}
