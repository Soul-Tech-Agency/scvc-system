"use client";

import { TriangleAlert } from "lucide-react";
import { useWatch, type Control } from "react-hook-form";

import { FormField } from "@/components/shared/form-field";
import { LabeledValue, LabeledValueList } from "@/components/shared/labeled-value";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { FieldLegend, FieldSet } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { InputGroup, InputGroupAddon, InputGroupInput, InputGroupText } from "@/components/ui/input-group";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import { onlyDigits } from "@/lib/masks";

import {
  BASE_MODES,
  CONTRIBUTION_CSTS,
  ICMS_CSTS,
  ORIGINS,
  TAX_FIELD_LABELS,
  exemptionReasons,
  goesOutWithCodeOnly,
  hasContributionRate,
  ibsCbsOptional,
  icmsFields,
  icmsOptional,
  optionText,
  taxFieldLabel,
  type IcmsField,
  type RuleTaxesInput,
  type TaxFieldPath,
  type TaxOption,
} from "../lib/rule-taxes";
import type { TaxRuleInput, TaxRuleValues } from "../schemas/tax-rule-schema";

export const TAX_FIELD_TEXTS = {
  choose: "Escolha",
  none: "Não informar",
  icms: "ICMS",
  pis: "PIS",
  cofins: "COFINS",
  ibsCbs: "IBS e CBS",
  ibsCbsHelp: "Se nada for preenchido aqui, a nota sai sem o grupo do IBS e da CBS.",
  benefit: "Benefício fiscal",
  benefitHelp: "8 ou 10 letras e números, ou SEM CBENEF.",
  exemptionHelp:
    "Com um motivo escolhido, a nota ainda não é emitida: o sistema não calcula o valor do ICMS desonerado.",
} as const;

const NONE = "none";

type TaxControl = Control<TaxRuleInput, unknown, TaxRuleValues>;
type TaxFieldProps = { control: TaxControl; name: TaxFieldPath; optional?: boolean };

export function codeOnlyText(cst: string): string {
  const missing = cst === "51" ? "a base, a alíquota e o diferimento" : "a base e a alíquota";
  return `Sem ${missing}, a nota sai só com o código ${cst} do ICMS, sem valores. Confirme com o contador se é isso mesmo.`;
}

export function pendingTaxesText(fields: readonly string[]): string {
  return `As notas desta regra não são emitidas enquanto faltar: ${fields.map(taxFieldLabel).join(", ")}. Preencha em Tributos.`;
}

export function WarningNotice({ children }: { children: string }) {
  return (
    <Alert variant="warning" role="status">
      <TriangleAlert aria-hidden="true" />
      <AlertDescription>{children}</AlertDescription>
    </Alert>
  );
}

function TaxSelect({
  control,
  name,
  options,
  optional = false,
  clearable = optional,
  description,
}: TaxFieldProps & { options: readonly TaxOption[]; clearable?: boolean; description?: string }) {
  return (
    <FormField
      control={control}
      name={name}
      label={TAX_FIELD_LABELS[name]}
      optional={optional}
      description={description}
      render={({ field, controlProps }) => (
        <Select
          value={field.value}
          onValueChange={(value) => field.onChange(value === NONE ? "" : value)}
          onOpenChange={(open) => {
            if (!open) field.onBlur();
          }}
        >
          <SelectTrigger {...controlProps} ref={field.ref} className="w-full max-md:h-11">
            <SelectValue placeholder={TAX_FIELD_TEXTS.choose}>
              {field.value === "" ? null : optionText(options, field.value)}
            </SelectValue>
          </SelectTrigger>
          <SelectContent position="popper" align="start">
            {clearable ? <SelectItem value={NONE}>{TAX_FIELD_TEXTS.none}</SelectItem> : null}
            {options.map((option) => (
              <SelectItem key={option.value} value={option.value}>
                {optionText(options, option.value)}
              </SelectItem>
            ))}
          </SelectContent>
        </Select>
      )}
    />
  );
}

function percentText(typed: string): string {
  const [whole = "", ...rest] = typed.replace(/[^\d.,]/g, "").split(/[.,]/);
  return rest.length === 0 ? whole : `${whole},${rest.join("")}`;
}

function TaxPercent({ control, name, optional }: TaxFieldProps) {
  return (
    <FormField
      control={control}
      name={name}
      label={TAX_FIELD_LABELS[name]}
      optional={optional}
      render={({ field, controlProps }) => (
        <InputGroup className="max-w-40 max-md:max-w-none">
          <InputGroupInput
            {...controlProps}
            {...field}
            onChange={(event) => field.onChange(percentText(event.target.value))}
            inputMode="decimal"
            autoComplete="off"
            maxLength={8}
            className="text-right tabular-nums"
          />
          <InputGroupAddon align="inline-end">
            <InputGroupText>%</InputGroupText>
          </InputGroupAddon>
        </InputGroup>
      )}
    />
  );
}

function TaxDigits({ control, name, optional, length }: TaxFieldProps & { length: number }) {
  return (
    <FormField
      control={control}
      name={name}
      label={TAX_FIELD_LABELS[name]}
      optional={optional}
      render={({ field, controlProps }) => (
        <Input
          {...controlProps}
          {...field}
          onChange={(event) => field.onChange(onlyDigits(event.target.value).slice(0, length))}
          inputMode="numeric"
          autoComplete="off"
          className="max-w-40 tabular-nums max-md:h-11 max-md:max-w-none"
        />
      )}
    />
  );
}

function IcmsFieldInput({ control, field, icms }: { control: TaxControl; field: IcmsField; icms: RuleTaxesInput["icms"] }) {
  const shared = { control, name: `taxes.icms.${field}`, optional: icmsOptional(field, icms) } as const;
  switch (field) {
    case "cst":
      return <TaxSelect {...shared} options={ICMS_CSTS} />;
    case "origin":
      return <TaxSelect {...shared} options={ORIGINS} />;
    case "base_mode":
      return <TaxSelect {...shared} clearable={icms.cst === "51" || icms.cst === "90"} options={BASE_MODES} />;
    case "exemption_reason":
      return <TaxSelect {...shared} options={exemptionReasons(icms.cst)} description={TAX_FIELD_TEXTS.exemptionHelp} />;
    default:
      return <TaxPercent {...shared} />;
  }
}

function ContributionFields({ control, tax, cst }: { control: TaxControl; tax: "pis" | "cofins"; cst: string }) {
  return (
    <FieldSet className="gap-4">
      <FieldLegend variant="label">{TAX_FIELD_TEXTS[tax]}</FieldLegend>
      <TaxSelect control={control} name={`taxes.${tax}.cst`} options={CONTRIBUTION_CSTS} />
      {hasContributionRate(cst) ? <TaxPercent control={control} name={`taxes.${tax}.rate`} /> : null}
    </FieldSet>
  );
}

export function TaxRuleTaxesFields({ control }: { control: TaxControl }) {
  const taxes = useWatch({ control, name: "taxes" });
  const { icms, ibs_cbs: ibsCbs } = taxes;
  return (
    <div className="flex flex-col gap-6">
      <FieldSet className="gap-4">
        <FieldLegend variant="label">{TAX_FIELD_TEXTS.icms}</FieldLegend>
        {icmsFields(icms.cst).map((field) => (
          <IcmsFieldInput key={field} control={control} field={field} icms={icms} />
        ))}
        <div aria-live="polite">
          {goesOutWithCodeOnly(icms) ? <WarningNotice>{codeOnlyText(icms.cst)}</WarningNotice> : null}
        </div>
      </FieldSet>
      <ContributionFields control={control} tax="pis" cst={taxes.pis.cst} />
      <ContributionFields control={control} tax="cofins" cst={taxes.cofins.cst} />
      <FieldSet className="gap-4">
        <FieldLegend variant="label">{TAX_FIELD_TEXTS.ibsCbs}</FieldLegend>
        <p className="text-sm text-muted-foreground">{TAX_FIELD_TEXTS.ibsCbsHelp}</p>
        <TaxDigits control={control} name="taxes.ibs_cbs.cst" optional={ibsCbsOptional("cst", ibsCbs)} length={3} />
        <TaxDigits
          control={control}
          name="taxes.ibs_cbs.class_code"
          optional={ibsCbsOptional("class_code", ibsCbs)}
          length={6}
        />
        {(["ibs_state_rate", "ibs_municipal_rate", "cbs_rate"] as const).map((field) => (
          <TaxPercent
            key={field}
            control={control}
            name={`taxes.ibs_cbs.${field}`}
            optional={ibsCbsOptional(field, ibsCbs)}
          />
        ))}
      </FieldSet>
      <FieldSet className="gap-4">
        <FieldLegend variant="label">{TAX_FIELD_TEXTS.benefit}</FieldLegend>
        <FormField
          control={control}
          name="taxes.benefit_code"
          label={TAX_FIELD_LABELS["taxes.benefit_code"]}
          optional
          description={TAX_FIELD_TEXTS.benefitHelp}
          render={({ field, controlProps }) => (
            <Input
              {...controlProps}
              {...field}
              onChange={(event) => field.onChange(event.target.value.toUpperCase())}
              autoComplete="off"
              maxLength={10}
              className="max-w-40 max-md:h-11 max-md:max-w-none"
            />
          )}
        />
      </FieldSet>
    </div>
  );
}

export function TaxRuleTaxesValues({ taxes }: { taxes: RuleTaxesInput }) {
  const { icms, pis, cofins, ibs_cbs: ibsCbs } = taxes;
  const percent = (value: string) => (value === "" ? null : <span className="tabular-nums">{`${value}%`}</span>);
  const code = (options: readonly TaxOption[], value: string) => (value === "" ? null : optionText(options, value));
  const icmsValues = {
    cst: code(ICMS_CSTS, icms.cst),
    origin: code(ORIGINS, icms.origin),
    base_mode: code(BASE_MODES, icms.base_mode),
    base_reduction: percent(icms.base_reduction),
    rate: percent(icms.rate),
    deferral: percent(icms.deferral),
    exemption_reason: code(exemptionReasons(icms.cst), icms.exemption_reason),
  };
  return (
    <>
      <LabeledValueList>
        {icmsFields(icms.cst).map((field) => (
          <LabeledValue key={field} label={TAX_FIELD_LABELS[`taxes.icms.${field}` as const]} value={icmsValues[field]} />
        ))}
        <LabeledValue label={TAX_FIELD_LABELS["taxes.pis.cst"]} value={code(CONTRIBUTION_CSTS, pis.cst)} />
        {hasContributionRate(pis.cst) ? (
          <LabeledValue label={TAX_FIELD_LABELS["taxes.pis.rate"]} value={percent(pis.rate)} />
        ) : null}
        <LabeledValue label={TAX_FIELD_LABELS["taxes.cofins.cst"]} value={code(CONTRIBUTION_CSTS, cofins.cst)} />
        {hasContributionRate(cofins.cst) ? (
          <LabeledValue label={TAX_FIELD_LABELS["taxes.cofins.rate"]} value={percent(cofins.rate)} />
        ) : null}
        <LabeledValue label={TAX_FIELD_LABELS["taxes.ibs_cbs.cst"]} value={ibsCbs.cst} />
        <LabeledValue label={TAX_FIELD_LABELS["taxes.ibs_cbs.class_code"]} value={ibsCbs.class_code} />
        {(["ibs_state_rate", "ibs_municipal_rate", "cbs_rate"] as const).map((field) => (
          <LabeledValue key={field} label={TAX_FIELD_LABELS[`taxes.ibs_cbs.${field}` as const]} value={percent(ibsCbs[field])} />
        ))}
        <LabeledValue label={TAX_FIELD_LABELS["taxes.benefit_code"]} value={taxes.benefit_code} />
      </LabeledValueList>
      {goesOutWithCodeOnly(icms) ? <WarningNotice>{codeOnlyText(icms.cst)}</WarningNotice> : null}
    </>
  );
}
