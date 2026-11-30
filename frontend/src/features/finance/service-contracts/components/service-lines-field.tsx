"use client";

import { useEffect, useState } from "react";
import { useFormState, useWatch, type UseFormReturn } from "react-hook-form";

import { FieldErrorMessage, FormField } from "@/components/shared/form-field";
import { MoneyInput } from "@/components/shared/money-input";
import { RadioField } from "@/components/shared/radio-field";
import { TextLink } from "@/components/shared/text-link";
import { Checkbox } from "@/components/ui/checkbox";
import { FieldSet } from "@/components/ui/field";
import { InputGroup, InputGroupAddon, InputGroupInput, InputGroupText } from "@/components/ui/input-group";
import { useCan } from "@/lib/account/active-company-context";
import { isInvalidNumber } from "@/lib/form-schemas";

import type { ServicePricing, ServiceType } from "../api/types";
import {
  DISCOUNT_CODES_PATH,
  PRICING_ADDONS,
  PRICING_LABELS,
  PRICING_LINES,
  SERVICE_TYPE_LABELS,
  exampleLine,
  isPricing,
  thousandthsOf,
} from "../lib/names";
import {
  EMPTY_LINE,
  parseBase,
  type ServiceContractFormInput,
  type ServiceContractFormValues,
} from "../schemas/service-contract-schema";

export const LINES_TEXTS = {
  pricing: "Como cobrar",
  price: "Preço",
  pricingFirst: "Escolha como cobrar primeiro.",
  base: "Umidade base",
  baseHelp: "Só a umidade acima desta conta. Exemplo: com base 14%, um ticket de 18% paga 4 pontos.",
  dryingNote: "A umidade vem do ticket: o desconto marcado como «Umidade» nos códigos de desconto da balança.",
  discountCodes: "Ver códigos de desconto",
};

const OF: Record<ServiceType, string> = { cleaning: "da limpeza", drying: "da secagem" };

function shownText(type: ServiceType, on: boolean): string {
  const plural = type === "cleaning" ? "Campos da limpeza" : "Campos da secagem";
  return `${plural} ${on ? "mostrados" : "ocultos"}`;
}

function useThrottledText(text: string): string {
  const [shown, setShown] = useState(text);
  useEffect(() => {
    const timer = window.setTimeout(() => setShown(text), 1_000);
    return () => window.clearTimeout(timer);
  }, [text]);
  return shown;
}

type Form = UseFormReturn<ServiceContractFormInput, unknown, ServiceContractFormValues>;

function ServiceBlock({ form, type, announce }: { form: Form; type: ServiceType; announce: (text: string) => void }) {
  const canSeeCodes = useCan("discount_alias:read");
  const line = useWatch({ control: form.control, name: type });
  const pricing = line.pricing;
  const options = (["per_sack", "per_ton", "per_sack_per_moisture_point"] as const)
    .filter((each) => type === "drying" || each !== "per_sack_per_moisture_point")
    .map((each) => ({ value: each, label: PRICING_LABELS[each], description: PRICING_LINES[each] }));
  const price = typeof line.price === "number" && !isInvalidNumber(line.price) && line.price > 0 ? line.price : null;
  const base = pricing === "per_sack_per_moisture_point" ? parseBase(line.base) : null;
  const baseThousandths = base && "value" in base ? thousandthsOf(base.value) : null;
  const example =
    pricing && price !== null && (pricing !== "per_sack_per_moisture_point" || baseThousandths !== null)
      ? exampleLine(pricing, price, baseThousandths)
      : null;
  const spoken = useThrottledText(example ?? "");

  const toggle = (checked: boolean) => {
    form.setValue(type, checked ? { ...EMPTY_LINE, on: true } : { ...EMPTY_LINE }, { shouldDirty: true });
    form.clearErrors("services");
    announce(shownText(type, checked));
  };

  return (
    <FieldSet className="gap-3 rounded-lg border p-4">
      <legend className="sr-only">{SERVICE_TYPE_LABELS[type]}</legend>
      <label className="flex min-h-11 items-center gap-3 text-base font-medium">
        <Checkbox checked={line.on} onCheckedChange={(checked) => toggle(checked === true)} />
        {SERVICE_TYPE_LABELS[type]}
      </label>
      {type === "drying" ? (
        <p className="text-sm text-muted-foreground">
          {LINES_TEXTS.dryingNote}{" "}
          {canSeeCodes ? <TextLink href={DISCOUNT_CODES_PATH}>{LINES_TEXTS.discountCodes}</TextLink> : null}
        </p>
      ) : null}
      {line.on ? (
        <div className="flex flex-col gap-4">
          <RadioField
            control={form.control}
            name={`${type}.pricing`}
            legend={LINES_TEXTS.pricing}
            options={options}
            onValueChange={(value) => {
              if (!isPricing(value)) return;
              if (value !== "per_sack_per_moisture_point") form.setValue(`${type}.base`, "");
            }}
            className={type === "drying" ? "md:grid-cols-3" : "md:grid-cols-2"}
          />
          <div className="grid grid-cols-1 gap-4 *:min-w-0 md:grid-cols-2">
            <FormField
              control={form.control}
              name={`${type}.price`}
              label={LINES_TEXTS.price}
              description={pricing ? undefined : LINES_TEXTS.pricingFirst}
              render={({ field, controlProps }) => (
                <MoneyInput
                  {...controlProps}
                  ref={field.ref}
                  name={field.name}
                  value={field.value}
                  onChange={field.onChange}
                  onBlur={field.onBlur}
                  disabled={!pricing}
                  aria-label={`${LINES_TEXTS.price} ${OF[type]}, ${pricing ? PRICING_ADDONS[pricing] : ""}`.replace(/, $/, "")}
                  suffix={pricing ? PRICING_ADDONS[pricing] : undefined}
                />
              )}
            />
            {pricing === "per_sack_per_moisture_point" ? (
              <FormField
                control={form.control}
                name={`${type}.base`}
                label={LINES_TEXTS.base}
                description={LINES_TEXTS.baseHelp}
                render={({ field, controlProps }) => (
                  <InputGroup className="md:max-w-48">
                    <InputGroupInput
                      {...controlProps}
                      ref={field.ref}
                      name={field.name}
                      value={field.value}
                      onChange={(event) => field.onChange(event.target.value.replace(/[^\d,.]/g, ""))}
                      onBlur={field.onBlur}
                      type="text"
                      inputMode="decimal"
                      autoComplete="off"
                      aria-label={`${LINES_TEXTS.base} ${OF[type]}, em porcentagem`}
                      className="text-right tabular-nums max-md:h-11"
                    />
                    <InputGroupAddon align="inline-end">
                      <InputGroupText>%</InputGroupText>
                    </InputGroupAddon>
                  </InputGroup>
                )}
              />
            ) : null}
          </div>
          {example ? <p className="scroll-mb-24 text-sm text-muted-foreground" aria-hidden="true">{example}</p> : null}
          <p aria-live="polite" className="sr-only">
            {spoken}
          </p>
        </div>
      ) : null}
    </FieldSet>
  );
}

export function ServiceLinesField({ form, announce }: { form: Form; announce: (text: string) => void }) {
  const { errors } = useFormState({ control: form.control, name: "services" });
  const message = errors.services?.message;
  return (
    <div className="flex flex-col gap-3" id="servicos">
      <ServiceBlock form={form} type="cleaning" announce={announce} />
      <ServiceBlock form={form} type="drying" announce={announce} />
      {message ? <FieldErrorMessage id="servicos-erro" message={message} /> : null}
    </div>
  );
}

export function pricingOf(value: string | null): ServicePricing | null {
  return value && isPricing(value) ? value : null;
}
