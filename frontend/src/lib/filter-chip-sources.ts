import type { FilterChip } from "@/components/shared/filter-chips";

export type PhoneChipSource = {
  key: string;
  label: string;
  value: string | null;
  onRemove: () => void;
};

export function phoneChips(sources: readonly PhoneChipSource[]): FilterChip[] {
  return sources.flatMap((source) =>
    source.value === null ? [] : [{ ...source, value: source.value, show: "phone" as const }],
  );
}

export function hiddenChips(sources: readonly PhoneChipSource[]): FilterChip[] {
  return sources.flatMap((source) => (source.value === null ? [] : [{ ...source, value: source.value }]));
}
