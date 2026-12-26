"use client";

import { useId } from "react";

import { Checkbox } from "@/components/ui/checkbox";
import { Field, FieldDescription, FieldError, FieldLabel, FieldLegend, FieldSet } from "@/components/ui/field";
import { Input } from "@/components/ui/input";

import type { DocumentFooter, FooterCompanyItem } from "../../api/types";
import { FOOTER_COMPANY_LABELS, FOOTER_TEXT_MAX, limited } from "../../lib/design";
import { counterFrom } from "./header-card";

export const FOOTER_TEXTS = {
  heading: "Rodapé",
  company: "Mostrar dados da companhia no rodapé",
  text: "Texto do rodapé (opcional)",
  help: "O rodapé sai em todas as páginas. O número do documento e a página saem sempre. Dado que faltar no cadastro fica de fora.",
};

const ITEMS = Object.keys(FOOTER_COMPANY_LABELS) as FooterCompanyItem[];

export function FooterCard({
  footer,
  errors,
  disabled,
  onChange,
}: {
  footer: DocumentFooter | null;
  errors: Record<string, string>;
  disabled: boolean;
  onChange: (footer: DocumentFooter | null, typing?: boolean) => void;
}) {
  const id = useId();
  const value = footer ?? { company: [], text: null };
  const error = errors["footer.text"];
  const counter = counterFrom(value.text ?? "", FOOTER_TEXT_MAX);
  const change = (next: DocumentFooter, typing = false) => onChange(next.company.length === 0 && next.text === null ? null : next, typing);
  return (
    <section aria-labelledby={`${id}-heading`} className="flex flex-col gap-4 rounded-md border p-3">
      <h3 id={`${id}-heading`} className="font-semibold">
        {FOOTER_TEXTS.heading}
      </h3>
      <FieldSet>
        <FieldLegend variant="label">{FOOTER_TEXTS.company}</FieldLegend>
        {ITEMS.map((item, index) => (
          <Field key={item} orientation="horizontal" className="max-md:min-h-11">
            <Checkbox
              id={`${id}-${item}`}
              checked={value.company.includes(item)}
              disabled={disabled}
              data-card-first={index === 0 ? "" : undefined}
              onCheckedChange={(checked) => change({ ...value, company: ITEMS.filter((each) => (each === item ? checked === true : value.company.includes(each))) })}
            />
            <FieldLabel htmlFor={`${id}-${item}`}>{FOOTER_COMPANY_LABELS[item]}</FieldLabel>
          </Field>
        ))}
      </FieldSet>
      <Field data-invalid={error ? "true" : undefined}>
        <FieldLabel htmlFor={`${id}-text`}>{FOOTER_TEXTS.text}</FieldLabel>
        <Input
          id={`${id}-text`}
          data-path="footer.text"
          autoComplete="off"
          className="max-md:h-11"
          value={value.text ?? ""}
          disabled={disabled}
          aria-invalid={error ? "true" : undefined}
          aria-describedby={`${id}-help`}
          onChange={(event) => change({ ...value, text: limited(event.target.value, FOOTER_TEXT_MAX) || null }, true)}
        />
        <div id={`${id}-help`} className="flex flex-col gap-1">
          {error ? <FieldError>{error}</FieldError> : null}
          {counter ? <FieldDescription className="tabular-nums">{counter}</FieldDescription> : null}
          <FieldDescription>{FOOTER_TEXTS.help}</FieldDescription>
        </div>
      </Field>
    </section>
  );
}
