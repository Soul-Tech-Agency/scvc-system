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

export type PercentInputProps = Omit<
  ComponentProps<"input">,
  "value" | "defaultValue" | "onChange" | "type"
> & {
  value: PercentFieldValue;
  onChange: (value: PercentFieldValue) => void;
};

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
  className,
  disabled,
  ...props
}: PercentInputProps) {
  const [text, setText] = useState(() => textOf(value) ?? "");
  const [synced, setSynced] = useState(value);

  if (synced !== value) {
    setSynced(value);
    const next = textOf(value);
    if (next !== null) setText(next);
  }

  const handleChange = (event: ChangeEvent<HTMLInputElement>) => {
    const nextText = sanitize(event.target.value);
    const next = valueOf(nextText);
    setText(nextText);
    setSynced(next);
    onChange(next);
  };

  return (
    <InputGroup data-disabled={disabled || undefined} className={className}>
      <InputGroupInput
        {...props}
        type="text"
        inputMode="decimal"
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
