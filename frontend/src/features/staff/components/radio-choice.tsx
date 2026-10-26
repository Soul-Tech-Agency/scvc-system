"use client";

import { Check } from "lucide-react";
import { useId, type ReactNode } from "react";

import { RadioGroupItem } from "@/components/ui/radio-group";
import { cn } from "@/lib/utils";

export function RadioChoice({
  value,
  label,
  description,
  invalid,
  disabled = false,
  showCheck = false,
  className,
}: {
  value: string;
  label: ReactNode;
  description?: ReactNode;
  invalid?: boolean;
  disabled?: boolean;
  showCheck?: boolean;
  className?: string;
}) {
  const id = useId();
  const labelId = `${id}-label`;
  const descriptionId = `${id}-description`;
  return (
    <label
      htmlFor={id}
      className={cn(
        "group/choice flex min-h-11 cursor-pointer items-start gap-3 rounded-lg border border-input px-3 py-2.5 transition-colors has-data-checked:border-primary has-data-checked:bg-accent has-[:focus-visible]:ring-2 has-[:focus-visible]:ring-ring has-[:focus-visible]:ring-offset-2 has-[:focus-visible]:ring-offset-background has-disabled:cursor-not-allowed",
        className,
      )}
    >
      <RadioGroupItem
        id={id}
        value={value}
        aria-labelledby={labelId}
        aria-describedby={description ? descriptionId : undefined}
        aria-invalid={invalid || undefined}
        disabled={disabled}
        className="mt-0.5"
      />
      <span className="flex min-w-0 flex-1 flex-col gap-0.5">
        <span id={labelId} className="text-sm font-medium wrap-anywhere">
          {label}
        </span>
        {description ? (
          <span id={descriptionId} className="text-sm wrap-anywhere text-muted-foreground">
            {description}
          </span>
        ) : null}
      </span>
      {showCheck ? (
        <Check
          aria-hidden="true"
          className="mt-0.5 size-4 shrink-0 text-primary opacity-0 group-has-data-checked/choice:opacity-100"
        />
      ) : null}
    </label>
  );
}
