"use client";

import { useId, useState, type ChangeEvent, type ComponentProps } from "react";

import {
  InputGroup,
  InputGroupAddon,
  InputGroupInput,
} from "@/components/ui/input-group";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import { isInvalidNumber, type NumberFieldValue } from "@/lib/form-schemas";
import { decimalOverZero, isZero, useSelectZero } from "@/lib/zero-input";
import {
  AREA_MESSAGES,
  AREA_UNITS,
  AREA_UNIT_ORDER,
  areaDecimalsMessage,
  areaToM2,
  formatArea,
  formatAreaAll,
  initialAreaUnit,
  isAreaUnit,
  m2ToArea,
  type AreaUnit,
} from "@/lib/units";
import { useDebouncedCallback } from "@/lib/use-debounced-callback";
import { cn } from "@/lib/utils";

export const AREA_UNIT_LABEL = "Unidade da área";
export const ECHO_DELAY_MS = 1_000;

export type AreaInputProps = Omit<
  ComponentProps<"input">,
  "value" | "defaultValue" | "onChange" | "type"
> & {
  value: NumberFieldValue;
  onChange: (value: NumberFieldValue) => void;
  defaultUnit?: AreaUnit;
  onUnitChange?: (unit: AreaUnit) => void;
  unitLabel?: string;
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

export function areaValueOf(text: string, unit: AreaUnit): NumberFieldValue {
  const result = areaToM2(text, unit);
  switch (result.status) {
    case "empty":
      return null;
    case "ok":
      return result.value;
    case "too-many-decimals":
      return { invalid: areaDecimalsMessage(unit) };
    case "too-large":
      return { invalid: AREA_MESSAGES.tooLarge };
    case "invalid":
      return { invalid: AREA_MESSAGES.required };
  }
}

export function areaEcho(value: NumberFieldValue): string | null {
  if (typeof value !== "number" || value <= 0) return null;
  return `= ${formatAreaAll(value)}`;
}

export function unitChangeAnnouncement(unit: AreaUnit, value: NumberFieldValue): string {
  const sentence = `${AREA_UNIT_LABEL}: ${AREA_UNITS[unit].name}.`;
  if (typeof value !== "number" || value <= 0) return sentence;
  return `${sentence} Agora são ${formatArea(value, unit)}.`;
}

export function AreaInput({
  value,
  onChange,
  defaultUnit,
  onUnitChange,
  unitLabel = AREA_UNIT_LABEL,
  className,
  disabled,
  "aria-describedby": describedBy,
  ...props
}: AreaInputProps) {
  const echoId = useId();
  const [unit, setUnit] = useState<AreaUnit>(
    () => defaultUnit ?? initialAreaUnit(typeof value === "number" ? value : null),
  );
  const [text, setText] = useState(() =>
    typeof value === "number" ? m2ToArea(value, unit) : "",
  );
  const [synced, setSynced] = useState(value);
  const [touched, setTouched] = useState(false);
  const [announcement, setAnnouncement] = useState("");
  const zeroHandlers = useSelectZero(isZero(value), props);
  const live = useDebouncedCallback((next: string) => setAnnouncement(next), ECHO_DELAY_MS);

  if (synced !== value) {
    setSynced(value);
    if (value === null) {
      setText("");
      setTouched(false);
    } else if (!isInvalidNumber(value)) {
      const shown = touched && text !== "" ? unit : (defaultUnit ?? initialAreaUnit(value));
      if (shown !== unit) setUnit(shown);
      setText(m2ToArea(value, shown));
    }
  }

  const emit = (nextText: string, nextUnit: AreaUnit) => {
    const next = areaValueOf(nextText, nextUnit);
    setText(nextText);
    setSynced(next);
    onChange(next);
    return next;
  };

  const handleChange = (event: ChangeEvent<HTMLInputElement>) => {
    setTouched(true);
    const next = emit(sanitize(isZero(value) ? decimalOverZero(event.target, text) : event.target.value), unit);
    live.run(areaEcho(next) ?? "");
  };

  const changeUnit = (raw: string) => {
    if (!isAreaUnit(raw) || raw === unit) return;
    setTouched(true);
    setUnit(raw);
    onUnitChange?.(raw);
    const next = emit(text, raw);
    live.cancel();
    setAnnouncement(unitChangeAnnouncement(raw, next));
  };

  const echo = areaEcho(value);
  const describedByIds = [describedBy, echo ? echoId : null].filter(Boolean).join(" ") || undefined;
  const { symbol } = AREA_UNITS[unit];

  return (
    <div className={cn("flex flex-col gap-1.5", className)}>
      <InputGroup data-disabled={disabled || undefined}>
        <InputGroupInput
          {...props}
          {...zeroHandlers}
          type="text"
          inputMode="decimal"
          autoComplete="off"
          disabled={disabled}
          value={text}
          onChange={handleChange}
          aria-describedby={describedByIds}
          className="text-right tabular-nums"
        />
        <InputGroupAddon align="inline-end">
          <Select value={unit} onValueChange={changeUnit} disabled={disabled}>
            <SelectTrigger
              size="sm"
              aria-label={`${unitLabel} ${symbol}`}
              className="border-0 shadow-none max-md:data-[size=sm]:h-11 dark:bg-transparent dark:hover:bg-transparent"
            >
              <SelectValue>{symbol}</SelectValue>
            </SelectTrigger>
            <SelectContent align="end">
              {AREA_UNIT_ORDER.map((option) => (
                <SelectItem key={option} value={option} textValue={AREA_UNITS[option].symbol}>
                  <span className="flex flex-col items-start">
                    <span>{AREA_UNITS[option].symbol}</span>
                    <span className="text-muted-foreground">{AREA_UNITS[option].description}</span>
                  </span>
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
        </InputGroupAddon>
      </InputGroup>
      {echo ? (
        <p id={echoId} className="text-sm text-muted-foreground tabular-nums">
          {echo}
        </p>
      ) : null}
      <p role="status" className="sr-only">
        {announcement}
      </p>
    </div>
  );
}
