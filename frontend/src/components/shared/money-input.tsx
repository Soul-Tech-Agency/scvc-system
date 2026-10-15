"use client";

import type { ChangeEvent, ClipboardEvent, ComponentProps } from "react";

import {
  InputGroup,
  InputGroupAddon,
  InputGroupInput,
  InputGroupText,
} from "@/components/ui/input-group";
import { onlyDigits } from "@/lib/masks";
import { centsFromDigits, formatMoneyInput, parseMoneyText } from "@/lib/money";

export type MoneyInputProps = Omit<
  ComponentProps<"input">,
  "value" | "defaultValue" | "onChange" | "type"
> & {
  value: number | null;
  onChange: (cents: number | null) => void;
  suffix?: string;
};

export function MoneyInput({
  value,
  onChange,
  suffix,
  className,
  disabled,
  onPaste,
  ...props
}: MoneyInputProps) {
  const display = formatMoneyInput(value);

  const handleChange = (event: ChangeEvent<HTMLInputElement>) => {
    const text = event.target.value;
    const cents = centsFromDigits(onlyDigits(text));
    if (cents === null || (cents === 0 && text.length < display.length)) {
      onChange(null);
      return;
    }
    onChange(cents);
  };

  const handlePaste = (event: ClipboardEvent<HTMLInputElement>) => {
    onPaste?.(event);
    if (event.defaultPrevented) return;
    event.preventDefault();
    const cents = parseMoneyText(event.clipboardData.getData("text"));
    if (cents !== null) onChange(cents);
  };

  return (
    <InputGroup data-disabled={disabled || undefined} className={className}>
      <InputGroupAddon>
        <InputGroupText>R$</InputGroupText>
      </InputGroupAddon>
      <InputGroupInput
        {...props}
        type="text"
        inputMode="numeric"
        autoComplete="off"
        disabled={disabled}
        value={display}
        onChange={handleChange}
        onPaste={handlePaste}
        className="text-right tabular-nums"
      />
      {suffix ? (
        <InputGroupAddon align="inline-end">
          <InputGroupText>{suffix}</InputGroupText>
        </InputGroupAddon>
      ) : null}
    </InputGroup>
  );
}
