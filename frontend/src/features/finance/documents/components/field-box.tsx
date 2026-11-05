"use client";

import { CircleAlert } from "lucide-react";
import { useId, type ReactNode } from "react";

import { FieldLabelText } from "@/components/shared/form-field";
import { Field, FieldDescription, FieldError, FieldLabel } from "@/components/ui/field";

export type FieldBoxControl = {
  id: string;
  "aria-invalid": true | undefined;
  "aria-describedby": string | undefined;
};

/** A labeled field with a helper and an error tied to the control, for the dialog's plain-state forms. */
export function FieldBox({
  label,
  optional = false,
  helper,
  error,
  className,
  children,
}: {
  label: ReactNode;
  optional?: boolean;
  helper?: ReactNode;
  error?: string | null;
  className?: string;
  children: (control: FieldBoxControl) => ReactNode;
}) {
  const id = useId();
  const helperId = `${id}-helper`;
  const errorId = `${id}-error`;
  const describedBy = error ? errorId : helper ? helperId : undefined;
  return (
    <Field data-invalid={error ? true : undefined} className={className}>
      <FieldLabel htmlFor={id}>
        <FieldLabelText label={label} optional={optional} />
      </FieldLabel>
      {children({ id, "aria-invalid": error ? true : undefined, "aria-describedby": describedBy })}
      {error ? (
        <FieldError id={errorId} className="flex items-start gap-1.5">
          <CircleAlert aria-hidden="true" className="mt-0.5 size-4 shrink-0" />
          <span>{error}</span>
        </FieldError>
      ) : helper ? (
        <FieldDescription id={helperId}>{helper}</FieldDescription>
      ) : null}
    </Field>
  );
}
