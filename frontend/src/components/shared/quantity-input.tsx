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
  type DecimalFieldValue,
  type DecimalQuantityValue,
  type NumberFieldValue,
} from "@/lib/form-schemas";
import { decimalInputText, parseDecimalText } from "@/lib/number-text";
import { decimalOverZero, isZero, useSelectZero } from "@/lib/zero-input";
import { useMediaQuery } from "@/lib/use-media-query";
import {
  DECIMAL_QUANTITY_DECIMALS,
  DECIMAL_QUANTITY_MESSAGES,
  QUANTITY_TOO_LARGE_MESSAGE,
  inputDecimals,
  parseKgDecimal,
  parseQuantity,
  quantityDecimalsMessage,
  quantityInputText,
  type DecimalQuantityUnitOption,
  type MeasureUnit,
  type QuantityBase,
  type QuantityUnit,
} from "@/lib/units";
import { cn } from "@/lib/utils";

export const UNIT_SELECT_LABEL = "Unidade";
export const KG_DECIMALS_MESSAGE = "Use até 3 casas decimais.";

const UNIT_TEXT: Record<MeasureUnit, string> = {
  kg: "kg",
  L: "L",
  sc: "sc",
  un: "un",
  ml: "ml",
  g: "g",
};

type InputProps = Omit<ComponentProps<"input">, "value" | "defaultValue" | "onChange" | "type"> & { unitLabel?: string };

export type StandardQuantityInputProps<U extends MeasureUnit = QuantityUnit> = InputProps & {
  value: NumberFieldValue;
  onChange: (value: NumberFieldValue) => void;
  unit: U;
  units?: readonly U[];
  onUnitChange?: (unit: U) => void;
  base?: QuantityBase;
  decimals?: undefined;
};

export type KgDecimalQuantityInputProps = InputProps & {
  base: "kg";
  decimals: 3;
  value: DecimalFieldValue;
  onChange: (value: DecimalFieldValue) => void;
  unit?: "kg";
};

export type DecimalModeQuantityInputProps = InputProps & {
  base: "decimal";
  units: readonly DecimalQuantityUnitOption[];
  value: DecimalQuantityValue;
  onChange: (value: DecimalQuantityValue) => void;
  unitInvalid?: boolean;
  stackOnPhone?: boolean;
  decimals?: undefined;
};

export type QuantityInputProps<U extends MeasureUnit = QuantityUnit> =
  | StandardQuantityInputProps<U>
  | KgDecimalQuantityInputProps
  | DecimalModeQuantityInputProps;

const MODE_PROPS: ReadonlySet<string> = new Set(["base", "decimals", "unit", "unitLabel"]);

function inputAttributes(props: object): InputProps {
  return Object.fromEntries(Object.entries(props).filter(([key]) => !MODE_PROPS.has(key)));
}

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

function valueOf(text: string, unit: MeasureUnit, base: QuantityBase | undefined): NumberFieldValue {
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

function textOf(value: NumberFieldValue, unit: MeasureUnit, base: QuantityBase | undefined): string | null {
  if (isInvalidNumber(value)) return null;
  return quantityInputText(value, unit, { base });
}

function useSyncedText<T>(value: T, textFor: (value: T) => string | null) {
  const [text, setText] = useState(() => textFor(value) ?? "");
  const [synced, setSynced] = useState(value);
  if (synced !== value) {
    setSynced(value);
    const next = textFor(value);
    if (next !== null) setText(next);
  }
  const accept = (nextText: string, next: T) => {
    setText(nextText);
    setSynced(next);
  };
  return [text, accept] as const;
}

function StandardQuantityInput<U extends MeasureUnit>({
  value,
  onChange,
  unit,
  units,
  onUnitChange,
  base,
  unitLabel = UNIT_SELECT_LABEL,
  className,
  disabled,
  ...props
}: StandardQuantityInputProps<U>) {
  const [text, setText] = useState(() => textOf(value, unit, base) ?? "");
  const [synced, setSynced] = useState<{ value: NumberFieldValue; unit: U }>({ value, unit });
  const zeroHandlers = useSelectZero(isZero(value), props);

  if (synced.value !== value || synced.unit !== unit) {
    setSynced({ value, unit });
    const next = textOf(value, unit, base);
    if (next !== null) setText(next);
  }

  const emit = (nextText: string, nextUnit: U) => {
    const next = valueOf(nextText, nextUnit, base);
    setText(nextText);
    setSynced({ value: next, unit: nextUnit });
    onChange(next);
  };

  const handleChange = (event: ChangeEvent<HTMLInputElement>) => {
    emit(sanitize(isZero(value) ? decimalOverZero(event.target, text) : event.target.value), unit);
  };

  const changeUnit = (nextUnit: U) => {
    if (nextUnit === unit) return;
    onUnitChange?.(nextUnit);
    if (value === null || isInvalidNumber(value)) {
      emit(text, nextUnit);
      return;
    }
    setText(quantityInputText(value, nextUnit, { base }));
    setSynced({ value, unit: nextUnit });
  };

  const choices: readonly U[] = base === "kg" ? [] : (units ?? []);
  const places = inputDecimals(unit, { base });

  return (
    <InputGroup data-disabled={disabled || undefined} className={className}>
      <InputGroupInput
        {...props}
        {...zeroHandlers}
        type="text"
        inputMode={places > 0 ? "decimal" : "numeric"}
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
              aria-label={unitLabel}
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

function kgDecimalValue(text: string): DecimalFieldValue {
  const result = parseKgDecimal(text);
  switch (result.status) {
    case "empty":
      return null;
    case "ok":
      return result.value;
    case "too-many-decimals":
      return { invalid: KG_DECIMALS_MESSAGE };
    case "too-large":
      return { invalid: QUANTITY_TOO_LARGE_MESSAGE };
    case "invalid":
      return { invalid: QUANTITY_MESSAGES.required };
  }
}

function decimalText(value: DecimalFieldValue): string | null {
  return isInvalidNumber(value) ? null : decimalInputText(value);
}

function KgDecimalQuantityInput({
  value,
  onChange,
  className,
  disabled,
  ...rest
}: KgDecimalQuantityInputProps) {
  const props = inputAttributes(rest);
  const [text, accept] = useSyncedText(value, decimalText);
  const zeroHandlers = useSelectZero(isZero(value), props);

  const handleChange = (event: ChangeEvent<HTMLInputElement>) => {
    const nextText = sanitize(isZero(value) ? decimalOverZero(event.target, text) : event.target.value);
    const next = kgDecimalValue(nextText);
    accept(nextText, next);
    onChange(next);
  };

  return (
    <InputGroup data-disabled={disabled || undefined} className={className}>
      <InputGroupInput
        {...props}
        {...zeroHandlers}
        type="text"
        inputMode="decimal"
        autoComplete="off"
        disabled={disabled}
        value={text}
        onChange={handleChange}
        className="text-right tabular-nums"
      />
      <InputGroupAddon align="inline-end">
        <InputGroupText>{UNIT_TEXT.kg}</InputGroupText>
      </InputGroupAddon>
    </InputGroup>
  );
}

function decimalQuantityOf(text: string): DecimalFieldValue {
  const result = parseDecimalText(text, DECIMAL_QUANTITY_DECIMALS);
  switch (result.status) {
    case "empty":
      return null;
    case "ok":
      return result.value;
    case "too-many-decimals":
      return { invalid: DECIMAL_QUANTITY_MESSAGES.decimals };
    case "invalid":
      return { invalid: DECIMAL_QUANTITY_MESSAGES.required };
  }
}

function DecimalModeQuantityInput({
  value,
  onChange,
  units,
  unitInvalid,
  stackOnPhone = false,
  unitLabel = UNIT_SELECT_LABEL,
  className,
  disabled,
  ...rest
}: DecimalModeQuantityInputProps) {
  const props = inputAttributes(rest);
  const isDesktop = useMediaQuery("(min-width: 768px)", true);
  const [text, accept] = useSyncedText(value.quantity, decimalText);
  const zeroHandlers = useSelectZero(isZero(value.quantity), props);
  const stacked = stackOnPhone && !isDesktop;

  const handleChange = (event: ChangeEvent<HTMLInputElement>) => {
    const nextText = sanitize(isZero(value.quantity) ? decimalOverZero(event.target, text) : event.target.value);
    const quantity = decimalQuantityOf(nextText);
    accept(nextText, quantity);
    onChange({ quantity, unit: value.unit });
  };

  const unitSelect = (
    <Select
      value={value.unit ?? ""}
      onValueChange={(unit) => onChange({ quantity: value.quantity, unit })}
      disabled={disabled}
    >
      <SelectTrigger
        size={stacked ? "default" : "sm"}
        aria-label={unitLabel}
        aria-invalid={unitInvalid || undefined}
        className={
          stacked
            ? "h-11 w-full"
            : "min-w-20 border-0 shadow-none max-md:data-[size=sm]:h-11 dark:bg-transparent dark:hover:bg-transparent"
        }
      >
        <SelectValue />
      </SelectTrigger>
      <SelectContent position="popper" align="end">
        {units.map((option) => (
          <SelectItem key={option.value} value={option.value}>
            {option.label}
          </SelectItem>
        ))}
      </SelectContent>
    </Select>
  );

  const field = (
    <InputGroup data-disabled={disabled || undefined} className={stacked ? undefined : className}>
      <InputGroupInput
        {...props}
        {...zeroHandlers}
        type="text"
        inputMode="decimal"
        autoComplete="off"
        disabled={disabled}
        value={text}
        onChange={handleChange}
        className="text-right tabular-nums"
      />
      {stacked ? null : <InputGroupAddon align="inline-end">{unitSelect}</InputGroupAddon>}
    </InputGroup>
  );

  if (!stacked) return field;
  return (
    <div className={cn("flex flex-col gap-2", className)}>
      {field}
      {unitSelect}
    </div>
  );
}

export function QuantityInput<U extends MeasureUnit = QuantityUnit>(props: QuantityInputProps<U>) {
  if (props.base === "decimal") return <DecimalModeQuantityInput {...props} />;
  if (props.decimals === 3) return <KgDecimalQuantityInput {...props} />;
  return <StandardQuantityInput {...props} />;
}
