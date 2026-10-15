import type { ReactNode } from "react";

import { EMPTY_VALUE } from "@/lib/formatters";
import { cn } from "@/lib/utils";

export function LabeledValueList({
  className,
  children,
}: {
  className?: string;
  children: ReactNode;
}) {
  return <dl className={cn("flex flex-col gap-3", className)}>{children}</dl>;
}

export function LabeledValue({
  label,
  value,
  action,
  className,
}: {
  label: ReactNode;
  value: ReactNode;
  action?: ReactNode;
  className?: string;
}) {
  const empty = value === null || value === undefined || value === "";
  return (
    <div
      className={cn(
        "flex flex-col gap-1 sm:grid sm:grid-cols-[10rem_1fr_auto] sm:items-center sm:gap-4",
        className,
      )}
    >
      <dt className="text-sm text-muted-foreground">{label}</dt>
      <dd className="min-w-0 break-words">
        {empty ? (
          <>
            <span aria-hidden="true">{EMPTY_VALUE}</span>
            <span className="sr-only">não informado</span>
          </>
        ) : (
          value
        )}
      </dd>
      {action ? <dd className="max-sm:mt-1">{action}</dd> : null}
    </div>
  );
}
