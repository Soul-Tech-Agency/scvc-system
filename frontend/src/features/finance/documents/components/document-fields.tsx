"use client";

import { Info } from "lucide-react";

import { DateInput } from "@/components/shared/date-input";
import { DocumentInput } from "@/components/shared/document-input";
import { LabeledValue, LabeledValueList } from "@/components/shared/labeled-value";
import { MoneyInput } from "@/components/shared/money-input";
import { Input } from "@/components/ui/input";
import { formatCalendarDate, formatMoney } from "@/lib/formatters";
import { isInvalidNumber } from "@/lib/form-schemas";
import { maskDocument } from "@/lib/masks";

import type { DocumentType } from "../api/types";
import { groupAccessKey } from "../lib/access-key";
import { deriveFromLine, maskLine } from "../lib/digitable-line";
import {
  normalizeFieldInput,
  specsOf,
  type FieldErrors,
  type FieldSpec,
  type FieldValue,
  type FieldValueMap,
} from "../lib/field-specs";
import { FieldBox } from "./field-box";

export const FIELD_TEXTS = {
  fromXml: "Preenchido pela nota (XML). Confira antes de anexar.",
  fromLine: "Calculado pela linha digitável",
  empty: "não informado",
} as const;

function displayOf(spec: FieldSpec, value: FieldValue | undefined): string | null {
  if (value === null || value === undefined || isInvalidNumber(value) || value === "") return null;
  if (spec.kind === "money") return typeof value === "number" ? formatMoney(value) : null;
  const text = String(value);
  if (spec.kind === "date") return formatCalendarDate(text);
  if (spec.kind === "party") return maskDocument(text);
  if (spec.kind === "access_key") return groupAccessKey(text);
  if (spec.kind === "line") return maskLine(text);
  return text;
}

function ReadOnlyList({ specs, values, caption }: { specs: readonly FieldSpec[]; values: FieldValueMap; caption: string }) {
  return (
    <div className="flex flex-col gap-2 rounded-md border bg-muted/40 p-3">
      <p className="flex items-center gap-1.5 text-sm text-muted-foreground">
        <Info aria-hidden="true" className="size-4 shrink-0" />
        <span>{caption}</span>
      </p>
      <LabeledValueList className="gap-2">
        {specs.map((spec) => (
          <LabeledValue key={spec.name} label={spec.label} value={displayOf(spec, values[spec.name])} />
        ))}
      </LabeledValueList>
    </div>
  );
}

export function DocumentFields({
  type,
  values,
  errors,
  locked,
  derived,
  disabled,
  lockedCaption = FIELD_TEXTS.fromXml,
  onChange,
  onBlurField,
}: {
  type: DocumentType | null;
  values: FieldValueMap;
  errors: FieldErrors;
  locked: ReadonlySet<string>;
  derived: ReadonlySet<string>;
  disabled: boolean;
  lockedCaption?: string;
  onChange: (name: string, value: FieldValue) => void;
  onBlurField?: (name: string) => void;
}) {
  const specs = specsOf(type);
  const lockedSpecs = specs.filter((spec) => locked.has(spec.name));
  const derivedSpecs = specs.filter((spec) => derived.has(spec.name) && !locked.has(spec.name));
  const typed = specs.filter((spec) => !locked.has(spec.name) && !derived.has(spec.name));
  const lineValue = String(values.digitable_line ?? "");
  const calculated = { ...values };
  if (derivedSpecs.length > 0) {
    const result = deriveFromLine(lineValue);
    calculated.due_on = result.due_on ?? "";
    calculated.amount = result.amount;
  }

  const control = (spec: FieldSpec, props: { id: string; "aria-invalid": true | undefined; "aria-describedby": string | undefined }) => {
    const raw = values[spec.name];
    const text = typeof raw === "string" ? raw : "";
    const common = { ...props, disabled, onBlur: () => onBlurField?.(spec.name) };
    switch (spec.kind) {
      case "money":
        return <MoneyInput {...common} value={isInvalidNumber(raw) || typeof raw === "number" || raw === null ? raw : null} onChange={(next) => onChange(spec.name, next)} />;
      case "date":
        return <DateInput {...common} value={text} onChange={(next) => onChange(spec.name, next)} />;
      case "party":
        return <DocumentInput {...common} value={text} onChange={(next) => onChange(spec.name, next)} />;
      case "access_key":
        return (
          <Input
            {...common}
            type="text"
            autoComplete="off"
            autoCapitalize="characters"
            spellCheck={false}
            value={groupAccessKey(text)}
            onChange={(event) => onChange(spec.name, normalizeFieldInput(spec, event.target.value))}
            className="font-mono tabular-nums"
          />
        );
      case "line":
        return (
          <Input
            {...common}
            type="text"
            inputMode="numeric"
            autoComplete="off"
            spellCheck={false}
            value={maskLine(text)}
            onChange={(event) => onChange(spec.name, normalizeFieldInput(spec, event.target.value))}
            className="font-mono tabular-nums"
          />
        );
      case "digits":
        return (
          <Input
            {...common}
            type="text"
            inputMode="numeric"
            autoComplete="off"
            value={text}
            onChange={(event) => onChange(spec.name, normalizeFieldInput(spec, event.target.value))}
          />
        );
      case "transaction":
        return (
          <Input
            {...common}
            type="text"
            autoComplete="off"
            spellCheck={false}
            value={text}
            onChange={(event) => onChange(spec.name, normalizeFieldInput(spec, event.target.value))}
            className="font-mono"
          />
        );
      default:
        return (
          <Input
            {...common}
            type="text"
            autoComplete="off"
            value={text}
            maxLength={spec.maxLength}
            onChange={(event) => onChange(spec.name, normalizeFieldInput(spec, event.target.value))}
          />
        );
    }
  };

  return (
    <div className="flex flex-col gap-4">
      {lockedSpecs.length > 0 ? <ReadOnlyList specs={lockedSpecs} values={values} caption={lockedCaption} /> : null}
      {typed.map((spec) => (
        <FieldBox key={spec.name} label={spec.label} optional error={errors[spec.name] ?? null}>
          {(props) => control(spec, props)}
        </FieldBox>
      ))}
      {derivedSpecs.length > 0 ? <ReadOnlyList specs={derivedSpecs} values={calculated} caption={FIELD_TEXTS.fromLine} /> : null}
    </div>
  );
}
