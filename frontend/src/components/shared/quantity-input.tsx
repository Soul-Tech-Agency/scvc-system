"use client";

import { useState, type ChangeEvent, type ComponentProps } from "react";

import {
  InputGroup,
  InputGroupAddon,
  InputGroupInput,
  InputGroupText,
} from "@/components/ui/input-group";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import {
  QUANTITY_MESSAGES,
  isInvalidNumber,
  type NumberFieldValue,
} from "@/lib/form-schemas";
import {
  QUANTITY_TOO_LARGE_MESSAGE,
  inputDecimals,
  parseQuantity,
  quantityDecimalsMessage,
  quantityInputText,
  type QuantityBase,
  type QuantityUnit,
} from "@/lib/units";

export const UNIT_SELECT_LABEL = "Unidade";

const UNIT_TEXT: Record<QuantityUnit, string> = {
  kg: "kg",
  L: "L",
  sc: "sc",
  un: "un",
};

export type QuantityInputProps = Omit<
  ComponentProps<"input">,
  "value" | "defaultValue" | "onChange" | "type"
> & {
  value: NumberFieldValue;
  onChange: (value: NumberFieldValue) => void;
  unit: QuantityUnit;
  units?: readonly QuantityUnit[];
  onUnitChange?: (unit: QuantityUnit) => void;
  base?: QuantityBase;
};

function sanitize(text: string): string {
  let result = "";
  let hasComma = false;
  for (const character of text) {
    if (character === ",") {
      if (hasComma) continue;
      hasComma = true;
      result += character;
    } else if (character === ".") {
      if (!hasComma) result += character;
    } else if (/\d/.test(character)) {
      result += character;
    }
  }
  return result;
}

function valueOf(
  text: string,
  unit: QuantityUnit,
  base: QuantityBase | undefined,
): NumberFieldValue {
  const result = parseQuantity(text, unit, { base });
  switch (result.status) {
    case "empty":
      return null;
    case "ok":
      return result.value;
    case "too-many-decimals":
      return { invalid: quantityDecimalsMessage(unit, { base }) };
    case "too-large":
      return { invalid: QUANTITY_TOO_LARGE_MESSAGE };
    case "invalid":
      return { invalid: QUANTITY_MESSAGES.required };
  }
}

function textOf(
  value: NumberFieldValue,
  unit: QuantityUnit,
  base: QuantityBase | undefined,
): string | null {
  if (isInvalidNumber(value)) return null;
  return quantityInputText(value, unit, { base });
}

export function QuantityInput({
  value,
  onChange,
  unit,
  units,
  onUnitChange,
  base,
  className,
  disabled,
  ...props
}: QuantityInputProps) {
  const [text, setText] = useState(() => textOf(value, unit, base) ?? "");
  const [synced, setSynced] = useState({ value, unit });

  if (synced.value !== value || synced.unit !== unit) {
    setSynced({ value, unit });
    const next = textOf(value, unit, base);
    if (next !== null) setText(next);
  }

  const emit = (nextText: string, nextUnit: QuantityUnit) => {
    const next = valueOf(nextText, nextUnit, base);
    setText(nextText);
    setSynced({ value: next, unit: nextUnit });
    onChange(next);
  };

  const handleChange = (event: ChangeEvent<HTMLInputElement>) => {
    emit(sanitize(event.target.value), unit);
  };

  const changeUnit = (nextUnit: QuantityUnit) => {
    if (nextUnit === unit) return;
    onUnitChange?.(nextUnit);
    if (value === null || isInvalidNumber(value)) {
      emit(text, nextUnit);
      return;
    }
    setText(quantityInputText(value, nextUnit, { base }));
    setSynced({ value, unit: nextUnit });
  };

  const choices = base === "kg" ? [] : (units ?? []);
  const decimals = inputDecimals(unit, { base });

  return (
    <InputGroup data-disabled={disabled || undefined} className={className}>
      <InputGroupInput
        {...props}
        type="text"
        inputMode={decimals > 0 ? "decimal" : "numeric"}
        autoComplete="off"
        disabled={disabled}
        value={text}
        onChange={handleChange}
        className="text-right tabular-nums"
      />
      <InputGroupAddon align="inline-end">
        {choices.length > 1 ? (
          <Select
            value={unit}
            onValueChange={(next) => {
              const chosen = choices.find((choice) => choice === next);
              if (chosen) changeUnit(chosen);
            }}
            disabled={disabled}
          >
            <SelectTrigger
              size="sm"
              aria-label={UNIT_SELECT_LABEL}
              className="border-0 shadow-none max-md:data-[size=sm]:h-11 dark:bg-transparent dark:hover:bg-transparent"
            >
              <SelectValue />
            </SelectTrigger>
            <SelectContent align="end">
              {choices.map((choice) => (
                <SelectItem key={choice} value={choice}>
                  {UNIT_TEXT[choice]}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
        ) : (
          <InputGroupText>{UNIT_TEXT[base ?? unit]}</InputGroupText>
        )}
      </InputGroupAddon>
    </InputGroup>
  );
}
