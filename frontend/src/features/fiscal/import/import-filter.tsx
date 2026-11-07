"use client";

import { Button } from "@/components/ui/button";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { useMediaQuery } from "@/lib/use-media-query";

export type FilterOption<T extends string> = { value: T; label: string; count: number };

export function ImportFilter<T extends string>({
  options,
  value,
  onChange,
  label,
}: {
  options: readonly FilterOption<T>[];
  value: T;
  onChange: (value: T) => void;
  label: string;
}) {
  const narrow = useMediaQuery("(max-width: 639px)", false);
  if (narrow) {
    return (
      <div className="flex items-center gap-2">
        <span className="text-sm">Mostrar:</span>
        <Select value={value} onValueChange={(next) => onChange(next as T)}>
          <SelectTrigger aria-label={label} className="h-11 min-w-0 flex-1">
            <SelectValue />
          </SelectTrigger>
          <SelectContent>
            {options.map((option) => (
              <SelectItem key={option.value} value={option.value} disabled={option.count === 0 && option.value !== value}>
                {`${option.label} (${option.count})`}
              </SelectItem>
            ))}
          </SelectContent>
        </Select>
      </div>
    );
  }
  return (
    <div role="group" aria-label={label} className="flex flex-wrap gap-2">
      {options.map((option) => (
        <Button
          key={option.value}
          type="button"
          size="sm"
          variant={option.value === value ? "default" : "outline"}
          aria-pressed={option.value === value}
          disabled={option.count === 0 && option.value !== value}
          onClick={() => onChange(option.value)}
          className="max-md:h-11"
        >
          {`${option.label} ${option.count}`}
        </Button>
      ))}
    </div>
  );
}
