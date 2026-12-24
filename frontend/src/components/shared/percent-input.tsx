"use client";

import { useState, type ChangeEvent, type ComponentProps } from "react";

import {
  InputGroup,
  InputGroupAddon,
  InputGroupInput,
  InputGroupText,
} from "@/components/ui/input-group";
import { isInvalidNumber, type PercentFieldValue } from "@/lib/form-schemas";
import {
  PERCENT_MESSAGES,
  parsePercentText,
  percentInputText,
  rateFromHundredths,
} from "@/lib/percent";
import { decimalOverZero, isZero, useSelectZero } from "@/lib/zero-input";

export type PercentInputProps = Omit<
  ComponentProps<"input">,
  "value" | "defaultValue" | "onChange" | "type"
> & {
  value: PercentFieldValue;
  onChange: (value: PercentFieldValue) => void;
} & ({ decimals?: 2; invalidMessage?: never } | { decimals: 0; invalidMessage: string });

function sanitize(text: string): string {
  let result = "";
  let hasSeparator = false;
  for (const character of text) {
    if (character === "," || character === ".") {
      if (hasSeparator) continue;
      hasSeparator = true;
      result += ",";
    } else if (/\d/.test(character)) {
      result += character;
    }
  }
  return result;
}

function wholeValueOf(text: string, invalidMessage: string): PercentFieldValue {
  if (text.includes(",")) return { invalid: invalidMessage };
  const digits = text.replace(/\D/g, "");
  if (digits === "") return null;
  return digits.replace(/^0+(?=\d)/, "");
}

function wholeTextOf(value: PercentFieldValue): string | null {
  if (isInvalidNumber(value)) return null;
  if (value === null) return "";
  return /^\d+$/.test(value) ? value : "";
}

function valueOf(text: string): PercentFieldValue {
  const result = parsePercentText(text);
  switch (result.status) {
    case "empty":
      return null;
    case "ok":
      return rateFromHundredths(result.hundredths);
    case "too-many-decimals":
    case "invalid":
      return { invalid: PERCENT_MESSAGES.range };
  }
}

function textOf(value: PercentFieldValue): string | null {
  if (isInvalidNumber(value)) return null;
  return percentInputText(value);
}

export function PercentInput({
  value,
  onChange,
  decimals = 2,
  invalidMessage,
  className,
  disabled,
  ...props
}: PercentInputProps) {
  const whole = decimals === 0;
  const display = whole ? wholeTextOf : textOf;
  const [text, setText] = useState(() => display(value) ?? "");
  const [synced, setSynced] = useState(value);
  const zeroHandlers = useSelectZero(isZero(value), props);

  if (synced !== value) {
    setSynced(value);
    const next = display(value);
    if (next !== null) setText(next);
  }

  const handleChange = (event: ChangeEvent<HTMLInputElement>) => {
    const nextText = sanitize(isZero(value) ? decimalOverZero(event.target, text) : event.target.value);
    const next = whole ? wholeValueOf(nextText, invalidMessage ?? "") : valueOf(nextText);
    setText(nextText);
    setSynced(next);
    onChange(next);
  };

  return (
    <InputGroup data-disabled={disabled || undefined} className={className}>
      <InputGroupInput
        {...props}
        {...zeroHandlers}
        type="text"
        inputMode={whole ? "numeric" : "decimal"}
        autoComplete="off"
        disabled={disabled}
        value={text}
        onChange={handleChange}
        className="text-right tabular-nums"
      />
      <InputGroupAddon align="inline-end">
        <InputGroupText>%</InputGroupText>
      </InputGroupAddon>
    </InputGroup>
  );
}
