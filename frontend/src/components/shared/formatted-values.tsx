import type { ReactNode } from "react";

import {
  EMPTY_VALUE,
  formatDate,
  formatDateTime,
  formatDateTimeSeconds,
  formatDateTimeText,
  formatDuration,
  formatMoney,
  formatTime,
  isBeyondSafeInteger,
} from "@/lib/formatters";
import { maskDocument, maskPhone } from "@/lib/masks";
import { formatFileSize } from "@/lib/files";
import { maskNcm } from "@/lib/fiscal-formats";
import {
  TooLargeValue,
  moneyTooLargeExplanation,
  quantityTooLargeExplanation,
  tooLargeExplanation,
} from "@/components/shared/too-large-value";
import {
  AREA_UNITS,
  AREA_UNIT_ORDER,
  formatArea,
  formatQuantity,
  isQuantityTooLarge,
  kgDecimalToGrams,
  type AreaUnit,
  type QuantityBase,
  type QuantityUnit,
} from "@/lib/units";
import { cn } from "@/lib/utils";

export const NOT_INFORMED_TEXT = "não informado";
export const SACA_TITLE = "saca de 60 kg";

export function EmptyValue({
  hiddenText = NOT_INFORMED_TEXT,
  className,
}: {
  hiddenText?: string;
  className?: string;
}) {
  return (
    <span className={className}>
      <span aria-hidden="true">{EMPTY_VALUE}</span>
      <span className="sr-only">{hiddenText}</span>
    </span>
  );
}

export type MoneyProps = {
  value: number | null | undefined;
  per?: string;
  emptyText?: string;
  className?: string;
};

export function Money({ value, per, emptyText, className }: MoneyProps) {
  if (value == null) return <EmptyValue hiddenText={emptyText} className={className} />;
  if (isBeyondSafeInteger(value)) {
    return <TooLargeValue explanation={moneyTooLargeExplanation(value)} className={className} />;
  }
  const text = formatMoney(value);
  return (
    <span className={cn("tabular-nums", value < 0 && "text-destructive", className)}>
      {per ? `${text} / ${per}` : text}
    </span>
  );
}

export type QuantityProps = {
  value: number | string | null | undefined;
  unit: QuantityUnit;
  base?: QuantityBase;
  signed?: boolean;
  also?: QuantityUnit;
  layout?: "stacked" | "inline";
  abbr?: boolean;
  emptyText?: string;
  className?: string;
};

function quantityText(
  value: number,
  unit: QuantityUnit,
  base: QuantityBase | undefined,
  signed: boolean,
  abbr: boolean,
): ReactNode {
  const formatted = formatQuantity(value, unit, { base });
  const text = signed && value > 0 ? `+${formatted}` : formatted;
  if (!abbr || unit !== "sc") return text;
  return (
    <>
      {text.slice(0, -unit.length)}
      <abbr title={SACA_TITLE}>{unit}</abbr>
    </>
  );
}

function kgDecimalGramDigits(value: string): string | null {
  const match = /^-?(\d+)(?:\.(\d{1,3}))?$/.exec(value.trim());
  if (!match) return null;
  return `${match[1]}${(match[2] ?? "").padEnd(3, "0")}`.replace(/^0+(?=\d)/, "");
}

export function Quantity({
  value,
  unit,
  base,
  signed = false,
  also,
  layout = "stacked",
  abbr = false,
  emptyText,
  className,
}: QuantityProps) {
  if (value == null) return <EmptyValue hiddenText={emptyText} className={className} />;
  if (typeof value === "string") {
    const grams = kgDecimalToGrams(value);
    if (grams !== null) {
      return (
        <Quantity
          value={grams}
          unit={unit}
          signed={signed}
          also={also}
          layout={layout}
          abbr={abbr}
          className={className}
        />
      );
    }
    const digits = kgDecimalGramDigits(value);
    if (digits === null) return <EmptyValue hiddenText={emptyText} className={className} />;
    return <TooLargeValue explanation={tooLargeExplanation(digits, "gramas", false)} className={className} />;
  }
  if (isQuantityTooLarge(value, { base })) {
    return (
      <TooLargeValue
        explanation={quantityTooLargeExplanation(value, unit, base)}
        className={className}
      />
    );
  }
  const main = quantityText(value, unit, base, signed, abbr);
  if (!also) return <span className={cn("tabular-nums", className)}>{main}</span>;
  const second = quantityText(value, also, base, signed, abbr);
  if (layout === "inline") {
    return (
      <span className={cn("tabular-nums", className)}>
        {main} ({second})
      </span>
    );
  }
  return (
    <span className={cn("inline-flex flex-col tabular-nums", className)}>
      <span>{main}</span>
      <span className="text-muted-foreground">{second}</span>
    </span>
  );
}

export type DateTimeFormat = "date" | "time" | "datetime" | "text" | "seconds";

const DATE_FORMATTERS: Record<DateTimeFormat, (value: string) => string> = {
  date: formatDate,
  time: formatTime,
  datetime: formatDateTime,
  text: formatDateTimeText,
  seconds: formatDateTimeSeconds,
};

export type DateTimeProps = {
  value: string | null | undefined;
  format?: DateTimeFormat;
  emptyText?: string;
  className?: string;
};

export function DateTime({ value, format = "datetime", emptyText, className }: DateTimeProps) {
  if (!value) return <EmptyValue hiddenText={emptyText} className={className} />;
  return (
    <time dateTime={value} className={cn("tabular-nums", className)}>
      {DATE_FORMATTERS[format](value)}
    </time>
  );
}

export type TextValueProps = {
  value: string | null | undefined;
  emptyText?: string;
  className?: string;
};

export function Document({ value, emptyText, className }: TextValueProps) {
  if (!value) return <EmptyValue hiddenText={emptyText} className={className} />;
  return <span className={cn("tabular-nums", className)}>{maskDocument(value)}</span>;
}

export function Phone({ value, emptyText, className }: TextValueProps) {
  if (!value) return <EmptyValue hiddenText={emptyText} className={className} />;
  return <span className={cn("tabular-nums", className)}>{maskPhone(value)}</span>;
}

export function Ncm({ value, emptyText, className }: TextValueProps) {
  if (!value) return <EmptyValue hiddenText={emptyText} className={className} />;
  return <span className={cn("tabular-nums", className)}>{maskNcm(value)}</span>;
}

export function FileSize({
  bytes,
  emptyText,
  className,
}: {
  bytes: number | null | undefined;
  emptyText?: string;
  className?: string;
}) {
  if (bytes == null) return <EmptyValue hiddenText={emptyText} className={className} />;
  return <span className={cn("tabular-nums", className)}>{formatFileSize(bytes)}</span>;
}

export function Duration({
  minutes,
  emptyText,
  className,
}: {
  minutes: number | null | undefined;
  emptyText?: string;
  className?: string;
}) {
  if (minutes == null) return <EmptyValue hiddenText={emptyText} className={className} />;
  return <span className={cn("tabular-nums", className)}>{formatDuration(minutes)}</span>;
}

export type AreaVariant = "full" | "stacked" | "value";

function AreaUnitText({ m2, unit, abbr }: { m2: number; unit: AreaUnit; abbr: boolean }) {
  const text = formatArea(m2, unit);
  const { symbol, name } = AREA_UNITS[unit];
  if (!abbr || unit === "hectare") return <>{text}</>;
  return (
    <>
      {text.slice(0, -symbol.length)}
      <abbr title={name}>alq.</abbr>
      {symbol.slice("alq.".length)}
    </>
  );
}

export function Area({
  m2,
  variant = "full",
  unit = "hectare",
  abbr = false,
  emptyText,
  className,
}: {
  m2: number | null | undefined;
  variant?: AreaVariant;
  unit?: AreaUnit;
  abbr?: boolean;
  emptyText?: string;
  className?: string;
}) {
  if (m2 == null) return <EmptyValue hiddenText={emptyText} className={className} />;
  if (variant === "value") {
    return (
      <span className={cn("tabular-nums", className)}>
        <AreaUnitText m2={m2} unit={unit} abbr={abbr} />
      </span>
    );
  }
  if (variant === "stacked") {
    return (
      <span className={cn("inline-flex flex-col tabular-nums", className)}>
        <span>
          <AreaUnitText m2={m2} unit="hectare" abbr={abbr} />
        </span>
        <span className="text-muted-foreground">
          <AreaUnitText m2={m2} unit="alqueire_paulista" abbr={abbr} />
          {" · "}
          <AreaUnitText m2={m2} unit="alqueire_mineiro" abbr={abbr} />
        </span>
      </span>
    );
  }
  return (
    <span className={cn("tabular-nums", className)}>
      {AREA_UNIT_ORDER.map((each, index) => (
        <span key={each}>
          {index > 0 ? " · " : null}
          <AreaUnitText m2={m2} unit={each} abbr={abbr} />
        </span>
      ))}
    </span>
  );
}
