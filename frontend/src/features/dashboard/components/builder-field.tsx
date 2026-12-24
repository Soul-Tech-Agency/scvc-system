import { useId, type ReactNode, type Ref } from "react";

import { FieldErrorMessage, FieldLabelText } from "@/components/shared/form-field";
import { Field, FieldDescription, FieldLabel } from "@/components/ui/field";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";

export type BuilderControlProps = {
  id: string;
  "aria-invalid": true | undefined;
  "aria-describedby": string | undefined;
};

export function BuilderField({
  id: givenId,
  label,
  optional,
  error,
  help,
  className,
  children,
}: {
  id?: string;
  label: string;
  optional?: boolean;
  error?: string;
  help?: ReactNode;
  className?: string;
  children: (props: BuilderControlProps) => ReactNode;
}) {
  const ownId = useId();
  const id = givenId ?? ownId;
  const errorId = `${ownId}-error`;
  const helpId = `${ownId}-help`;
  return (
    <Field data-invalid={error ? true : undefined} className={className}>
      <FieldLabel htmlFor={id}>
        <FieldLabelText label={label} optional={optional} />
      </FieldLabel>
      {children({
        id,
        "aria-invalid": error ? true : undefined,
        "aria-describedby": [error ? errorId : null, help ? helpId : null].filter(Boolean).join(" ") || undefined,
      })}
      {error ? <FieldErrorMessage id={errorId} message={error} /> : null}
      {help ? <FieldDescription id={helpId}>{help}</FieldDescription> : null}
    </Field>
  );
}

export type SelectOption = { value: string; label: string; description?: string };

export function OptionSelect({
  value,
  options,
  placeholder,
  onChange,
  onClose,
  ref,
  ...props
}: Partial<BuilderControlProps> & {
  value: string | null;
  options: readonly SelectOption[];
  placeholder?: string;
  onChange: (value: string) => void;
  onClose?: () => void;
  ref?: Ref<HTMLButtonElement>;
  "aria-label"?: string;
}) {
  const chosen = options.find((option) => option.value === value);
  return (
    <Select
      value={chosen ? chosen.value : ""}
      onValueChange={(next) => {
        if (next) onChange(next);
      }}
      onOpenChange={(open) => {
        if (!open) onClose?.();
      }}
    >
      <SelectTrigger ref={ref} className="w-full min-w-0" {...props}>
        <SelectValue placeholder={placeholder}>
          <span className="truncate">{chosen?.label ?? placeholder}</span>
        </SelectValue>
      </SelectTrigger>
      <SelectContent position="popper" align="start">
        {options.map((option) => (
          <SelectItem key={option.value} value={option.value} textValue={option.label}>
            <span className="flex min-w-0 flex-col items-start">
              <span>{option.label}</span>
              {option.description ? (
                <span className="text-muted-foreground">{option.description}</span>
              ) : null}
            </span>
          </SelectItem>
        ))}
      </SelectContent>
    </Select>
  );
}
