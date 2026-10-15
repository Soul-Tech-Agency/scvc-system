"use client";

import { CircleAlert } from "lucide-react";
import { useId, type ReactNode } from "react";
import {
  Controller,
  type Control,
  type ControllerFieldState,
  type ControllerRenderProps,
  type FieldPath,
  type FieldValues,
} from "react-hook-form";

import {
  Field,
  FieldDescription,
  FieldError,
  FieldLabel,
} from "@/components/ui/field";
import { cn } from "@/lib/utils";

export const OPTIONAL_MARK = "(opcional)";

export type FieldControlProps = {
  id: string;
  "aria-invalid": true | undefined;
  "aria-describedby": string | undefined;
  "aria-required": true | undefined;
};

export type FormFieldRenderProps<
  TFieldValues extends FieldValues,
  TName extends FieldPath<TFieldValues>,
> = {
  field: ControllerRenderProps<TFieldValues, TName>;
  fieldState: ControllerFieldState;
  controlProps: FieldControlProps;
};

export type FormFieldProps<
  TFieldValues extends FieldValues,
  TName extends FieldPath<TFieldValues>,
  TTransformed = TFieldValues,
> = {
  control?: Control<TFieldValues, unknown, TTransformed>;
  name: TName;
  label: ReactNode;
  optional?: boolean;
  hideLabel?: boolean;
  description?: ReactNode;
  className?: string;
  render: (props: FormFieldRenderProps<TFieldValues, TName>) => ReactNode;
};

export function FieldLabelText({
  label,
  optional,
}: {
  label: ReactNode;
  optional?: boolean;
}) {
  return (
    <>
      {label}
      {optional ? (
        <>
          {" "}
          <span className="font-normal text-muted-foreground">{OPTIONAL_MARK}</span>
        </>
      ) : null}
    </>
  );
}

export function FieldErrorMessage({
  id,
  message,
}: {
  id: string;
  message: ReactNode;
}) {
  return (
    <FieldError id={id} className="flex items-start gap-1.5">
      <CircleAlert aria-hidden="true" className="mt-0.5 size-4 shrink-0" />
      <span>{message}</span>
    </FieldError>
  );
}

export function FormField<
  TFieldValues extends FieldValues,
  TName extends FieldPath<TFieldValues>,
  TTransformed = TFieldValues,
>({
  control,
  name,
  label,
  optional = false,
  hideLabel = false,
  description,
  className,
  render,
}: FormFieldProps<TFieldValues, TName, TTransformed>) {
  const id = useId();
  const descriptionId = `${id}-description`;
  const errorId = `${id}-error`;

  return (
    <Controller
      control={control}
      name={name}
      render={({ field, fieldState }) => {
        const message = fieldState.error?.message;
        const invalid = Boolean(message);
        const describedBy = invalid
          ? errorId
          : description
            ? descriptionId
            : undefined;
        return (
          <Field data-invalid={invalid || undefined} className={className}>
            <FieldLabel htmlFor={id} className={cn(hideLabel && "sr-only")}>
              <FieldLabelText label={label} optional={optional} />
            </FieldLabel>
            {render({
              field,
              fieldState,
              controlProps: {
                id,
                "aria-invalid": invalid || undefined,
                "aria-describedby": describedBy,
                "aria-required": optional ? undefined : true,
              },
            })}
            {invalid ? (
              <FieldErrorMessage id={errorId} message={message} />
            ) : description ? (
              <FieldDescription id={descriptionId}>{description}</FieldDescription>
            ) : null}
          </Field>
        );
      }}
    />
  );
}
