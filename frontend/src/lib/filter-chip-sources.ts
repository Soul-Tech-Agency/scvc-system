import type { FilterChip } from "@/components/shared/filter-chips";
import { PERIOD_PRESET_LABELS, periodLabel, type PeriodValue } from "@/lib/period";

export type PhoneChipSource = {
  key: string;
  label: string;
  value: string | null;
  onRemove: () => void;
};

export function periodChipValue(value: PeriodValue): string {
  return value.preset === "todos" ? PERIOD_PRESET_LABELS.todos : periodLabel(value);
}

export function phoneChips(sources: readonly PhoneChipSource[]): FilterChip[] {
  return sources.flatMap((source) =>
    source.value === null ? [] : [{ ...source, value: source.value, show: "phone" as const }],
  );
}

export function hiddenChips(sources: readonly PhoneChipSource[]): FilterChip[] {
  return sources.flatMap((source) => (source.value === null ? [] : [{ ...source, value: source.value }]));
}
