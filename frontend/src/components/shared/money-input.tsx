"use client";

import { useState, type ChangeEvent, type ClipboardEvent, type ComponentProps } from "react";

import {
  InputGroup,
  InputGroupAddon,
  InputGroupInput,
  InputGroupText,
} from "@/components/ui/input-group";
import { isInvalidNumber, type NumberFieldValue } from "@/lib/form-schemas";
import {
  MONEY_CAP_CENTS,
  MONEY_TOO_LARGE_MESSAGE,
  formatCentsDigits,
  formatMoneyInput,
  isWithinMoneyCap,
  parseMoneyDigits,
  significantDigits,
} from "@/lib/money";
import { digitsOverZero, isZero, useFilledInput } from "@/lib/filled-input";

export type MoneyInputProps = Omit<
  ComponentProps<"input">,
  "value" | "defaultValue" | "onChange" | "type"
> & {
  value: NumberFieldValue;
  onChange: (cents: NumberFieldValue) => void;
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
  const [tooLarge, setTooLarge] = useState<string | null>(null);
  const filled = useFilledInput(value, props);
  const display =
    isInvalidNumber(value) && tooLarge !== null
      ? formatCentsDigits(tooLarge)
      : formatMoneyInput(isInvalidNumber(value) ? null : value);

  const emit = (digits: string) => {
    if (isWithinMoneyCap(digits)) {
      setTooLarge(null);
      onChange(Number(digits));
      return;
    }
    setTooLarge(digits);
    onChange({ invalid: MONEY_TOO_LARGE_MESSAGE });
  };

  const handleChange = (event: ChangeEvent<HTMLInputElement>) => {
    const text = isZero(value) ? digitsOverZero(event.target, display) : event.target.value;
    const digits = significantDigits(text);
    if (digits === "" || (digits === "0" && text !== "0" && text.length < display.length)) {
      setTooLarge(null);
      onChange(null);
      return;
    }
    if (text.length > display.length && !isWithinMoneyCap(digits)) {
      setTooLarge(String(MONEY_CAP_CENTS));
      onChange({ invalid: MONEY_TOO_LARGE_MESSAGE });
      return;
    }
    emit(digits);
  };

  const handlePaste = (event: ClipboardEvent<HTMLInputElement>) => {
    onPaste?.(event);
    if (event.defaultPrevented) return;
    event.preventDefault();
    const digits = parseMoneyDigits(event.clipboardData.getData("text"));
    if (digits === null) return;
    filled.markTyped();
    emit(digits);
  };

  return (
    <InputGroup data-disabled={disabled || undefined} className={className}>
      <InputGroupAddon>
        <InputGroupText>R$</InputGroupText>
      </InputGroupAddon>
      <InputGroupInput
        {...props}
        {...filled.handlers}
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
