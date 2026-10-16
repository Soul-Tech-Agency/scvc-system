"use client";

import type { LucideIcon } from "lucide-react";
import { useId, type ReactNode } from "react";

import { RadioGroupItem } from "@/components/ui/radio-group";
import { cn } from "@/lib/utils";

export function ChoiceOption({
  value,
  label,
  icon: Icon,
  invalid,
  describedBy,
  disabled,
  className,
}: {
  value: string;
  label: ReactNode;
  icon?: LucideIcon;
  invalid?: boolean;
  describedBy?: string;
  disabled?: boolean;
  className?: string;
}) {
  const id = useId();
  return (
    <label
      htmlFor={id}
      className={cn(
        "flex min-h-11 cursor-pointer items-center gap-3 rounded-lg border border-input px-3 py-2 transition-colors has-data-checked:border-primary has-data-checked:bg-accent has-[:focus-visible]:ring-2 has-[:focus-visible]:ring-ring has-[:focus-visible]:ring-offset-2 has-[:focus-visible]:ring-offset-background has-disabled:cursor-not-allowed has-disabled:opacity-60",
        className,
      )}
    >
      <RadioGroupItem
        id={id}
        value={value}
        disabled={disabled}
        aria-invalid={invalid || undefined}
        aria-describedby={describedBy}
      />
      {Icon ? <Icon aria-hidden="true" className="size-4 shrink-0 text-muted-foreground" /> : null}
      <span className="min-w-0 text-sm font-medium wrap-anywhere">{label}</span>
    </label>
  );
}
