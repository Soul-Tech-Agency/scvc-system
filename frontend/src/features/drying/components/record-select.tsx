"use client";

import type { KeyboardEventHandler, Ref } from "react";

import { Select, SelectContent, SelectGroup, SelectItem, SelectSeparator, SelectTrigger, SelectValue } from "@/components/ui/select";
import { cn } from "@/lib/utils";

const CREATE_VALUE = "__cadastrar__";

export type RecordOption = { id: string; name: string };

export function RecordSelect({
  id,
  value,
  onChange,
  options,
  placeholder,
  createLabel,
  onCreate,
  disabled,
  className,
  ref,
  onBlur,
  onKeyDown,
  ...aria
}: {
  id?: string;
  value: string | null;
  onChange: (value: string) => void;
  options: readonly RecordOption[];
  placeholder: string;
  createLabel?: string;
  onCreate?: () => void;
  disabled?: boolean;
  className?: string;
  ref?: Ref<HTMLButtonElement>;
  onBlur?: () => void;
  onKeyDown?: KeyboardEventHandler<HTMLButtonElement>;
  "aria-invalid"?: boolean;
  "aria-describedby"?: string;
}) {
  const current = options.find((option) => option.id === value);
  return (
    <Select
      value={current ? current.id : ""}
      disabled={disabled}
      onValueChange={(next) => {
        if (next === CREATE_VALUE) {
          onCreate?.();
          return;
        }
        onChange(next);
      }}
      onOpenChange={(open) => {
        if (!open) onBlur?.();
      }}
    >
      <SelectTrigger id={id} ref={ref} onKeyDown={onKeyDown} className={cn("w-full max-md:h-11", className)} {...aria}>
        <SelectValue placeholder={placeholder} />
      </SelectTrigger>
      <SelectContent position="popper" align="start">
        <SelectGroup>
          {options.map((option) => (
            <SelectItem key={option.id} value={option.id} className="max-md:min-h-11">
              {option.name}
            </SelectItem>
          ))}
        </SelectGroup>
        {createLabel && onCreate ? (
          <>
            {options.length > 0 ? <SelectSeparator /> : null}
            <SelectItem value={CREATE_VALUE} className="max-md:min-h-11">
              {createLabel}
            </SelectItem>
          </>
        ) : null}
      </SelectContent>
    </Select>
  );
}
