"use client";

import { useQuery } from "@tanstack/react-query";
import { ChevronDown, Info } from "lucide-react";
import { useId, useState } from "react";
import { useFormState, useWatch, type UseFormReturn } from "react-hook-form";

import { DateInput } from "@/components/shared/date-input";
import { FormField } from "@/components/shared/form-field";
import { LabeledValue, LabeledValueList } from "@/components/shared/labeled-value";
import { MoneyInput } from "@/components/shared/money-input";
import { PartnerCombobox } from "@/components/shared/partner-combobox";
import { PercentInput } from "@/components/shared/percent-input";
import { WarningNote } from "@/components/shared/warning-note";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Collapsible, CollapsibleContent, CollapsibleTrigger } from "@/components/ui/collapsible";
import { useCan } from "@/lib/account/active-company-context";
import { formatCalendarDate } from "@/lib/formatters";
import { partnerQueryOptions } from "@/lib/records/partners";
import { cn } from "@/lib/utils";
import { isCalendarDate } from "@/lib/validators";

import type { Contract, ContractBrokerage } from "../api/contracts";
import {
  FIXED_PAID,
  FIXED_PAID_UNKNOWN,
  RATE_KINDS,
  RATE_KIND_TEXTS,
  commissionSentence,
  isRateKind,
} from "../lib/brokerage";
import { REMOVED_PARTNER_LABEL } from "../lib/labels";
import { usePoliteText } from "../lib/use-polite-text";
import { rateTermsOfForm, type ContractFormInput, type ContractFormValues } from "../schemas/contract-schema";
import { choosesLeftover } from "./broker-leftover-dialog";
import { RadioField } from "@/components/shared/radio-field";

export const BROKER_TEXTS = {
  group: "Corretor",
  broker: "Corretor",
  clear: "Limpar corretor",
  rateKind: "Como a comissão é calculada",
  perSack: "Comissão por saca",
  percent: "Percentual da comissão",
  fixed: "Valor da comissão",
  per: "por saca",
  dueOn: "Data de pagamento ao corretor",
  base: "Percentual sobre",
  gross: "Valor bruto",
  net: "Valor líquido",
  netHelp: "Menos os impostos retidos na compra.",
  dueOnHelp:
    "Deixe em branco se o corretor vai receber depois, por exemplo no fim da safra. Sem data, as comissões ficam «a pagar, sem data» e a conta a pagar só nasce quando você definir a data.",
  shown: "Campos do corretor mostrados",
  hidden: "Campos do corretor ocultos",
  leaves: "O corretor sai deste contrato ao salvar.",
  beforePayment: "Enquanto a conta do corretor não tem pagamento, você escolhe ao salvar se a mudança vale para as comissões que já existem.",
  afterPayment:
    "A comissão deste corretor já tem pagamento. Mudar o corretor, o valor ou a data não altera o que já foi ganho nem pago: vale para as cargas com data a partir de hoje.",
  afterPaymentChoice:
    "A comissão deste corretor já tem pagamento. Mudar o valor ou a data vale para as cargas com data a partir de hoje. Ao trocar ou tirar o corretor, você escolhe o que fazer com o que falta pagar a ele.",
  fixedChoice: "Ao trocar ou tirar o corretor, você escolhe o que fazer com o que falta.",
  unknownPayment:
    "Você não vê as comissões nem os pagamentos do corretor. Se a conta dele já tem pagamento, mudar o corretor, o valor ou a data não altera o que já foi ganho nem pago: vale para as cargas com data a partir de hoje.",
  dateLocked: "Não muda depois do pagamento.",
  paidRemoved: "A comissão deste corretor já tem pagamento.",
};

export const BROKER_FIELDS = [
  "broker",
  "rateKind",
  "ratePerSack",
  "ratePercent",
  "rateFixed",
  "brokerDueOn",
  "brokerBase",
] as const;

type ContractForm = UseFormReturn<ContractFormInput, unknown, ContractFormValues>;

export function fixedDateLocked(current: Contract | null, values: { broker: string | null; rateKind: string }): boolean {
  const brokerage = current?.brokerage;
  if (!brokerage || brokerage.title_has_settlements !== true) return false;
  return brokerage.rate.kind === "fixed" && values.rateKind === "fixed" && values.broker === brokerage.broker_id;
}

export function removesPaidBroker(current: Contract | null, broker: string | null): boolean {
  const brokerage = current?.brokerage;
  return brokerage?.title_has_settlements === true && broker !== brokerage.broker_id;
}

function paidNotice(brokerage: ContractBrokerage, canReadTitles: boolean): string {
  const chooses = canReadTitles && choosesLeftover(brokerage);
  if (brokerage.rate.kind === "fixed") return chooses ? `${FIXED_PAID} ${BROKER_TEXTS.fixedChoice}` : FIXED_PAID;
  return chooses ? BROKER_TEXTS.afterPaymentChoice : BROKER_TEXTS.afterPayment;
}

export function ContractBrokerFields({
  form,
  current,
  onAnnounce,
}: {
  form: ContractForm;
  current: Contract | null;
  onAnnounce: (text: string) => void;
}) {
  const id = useId();
  const sentenceId = `${id}-sentence`;
  const canReadCommissions = useCan("commission:read");
  const canReadTitles = useCan("title:read");
  const canReadPartners = useCan("partner:read");
  const brokerage = current?.brokerage ?? null;
  const values = useWatch({ control: form.control });
  const broker = values.broker ?? null;
  const rateKind = isRateKind(values.rateKind) ? values.rateKind : "per_sack";
  const kind = values.kind ?? current?.kind ?? "sale";
  const { errors } = useFormState({ control: form.control, name: [...BROKER_FIELDS] });
  const hasErrors = BROKER_FIELDS.some((field) => Boolean(errors[field]));
  const [open, setOpen] = useState(() => brokerage !== null || broker !== null);
  const [names, setNames] = useState<Readonly<Record<string, string>>>(() =>
    brokerage ? { [brokerage.broker_id]: brokerage.broker_name ?? REMOVED_PARTNER_LABEL } : {},
  );
  const known = broker ? names[broker] : undefined;
  const partner = useQuery({
    ...partnerQueryOptions(broker ?? ""),
    enabled: broker !== null && known === undefined && canReadPartners,
  });
  const brokerName = known ?? partner.data?.name ?? null;
  const [ratePerSack, ratePercent, rateFixed] = useWatch({
    control: form.control,
    name: ["ratePerSack", "ratePercent", "rateFixed"],
  });
  const terms = rateTermsOfForm({ rateKind, ratePerSack, ratePercent, rateFixed });
  const typedDate = (values.brokerDueOn ?? "").trim();
  const dueOn = isCalendarDate(typedDate) ? typedDate : null;
  const dateReady = typedDate === "" || dueOn !== null;
  const sentence =
    broker && brokerName && terms && dateReady
      ? commissionSentence({ broker: brokerName, terms, contractKind: kind, dueOn, onNet: values.brokerBase === "net" })
      : "";
  const paidRemoved = removesPaidBroker(current, broker);
  const polite = usePoliteText(paidRemoved ? [BROKER_TEXTS.paidRemoved, sentence].filter(Boolean).join(" ") : sentence);
  const dateLocked = fixedDateLocked(current, { broker, rateKind });

  const changeBroker = (next: string | null, name: string | null) => {
    const before = form.getValues("broker");
    if (next && name) setNames((previous) => ({ ...previous, [next]: name }));
    form.setValue("broker", next, { shouldDirty: true, shouldValidate: form.formState.isSubmitted });
    if (next === null) {
      form.setValue("ratePerSack", null, { shouldDirty: true });
      form.setValue("ratePercent", null, { shouldDirty: true });
      form.setValue("rateFixed", null, { shouldDirty: true });
      form.setValue("brokerDueOn", "", { shouldDirty: true });
      form.setValue("rateKind", "per_sack", { shouldDirty: true });
      form.clearErrors(["ratePerSack", "ratePercent", "rateFixed", "brokerDueOn"]);
      if (before !== null) onAnnounce(BROKER_TEXTS.hidden);
    } else if (before === null) {
      onAnnounce(BROKER_TEXTS.shown);
    }
  };

  const notice = (() => {
    if (!brokerage) return null;
    if (!canReadCommissions) {
      return (
        <Alert variant="info" role="status">
          <Info aria-hidden="true" />
          <AlertDescription>
            {brokerage.rate.kind === "fixed" ? FIXED_PAID_UNKNOWN : BROKER_TEXTS.unknownPayment}
          </AlertDescription>
        </Alert>
      );
    }
    if (brokerage.title_has_settlements) {
      return (
        <Alert variant="info" role="status">
          <Info aria-hidden="true" />
          <AlertDescription>{paidNotice(brokerage, canReadTitles)}</AlertDescription>
        </Alert>
      );
    }
    return <p className="text-sm text-muted-foreground">{BROKER_TEXTS.beforePayment}</p>;
  })();

  return (
    <Collapsible open={open || hasErrors} onOpenChange={setOpen} className="flex min-w-0 flex-col gap-4">
      <CollapsibleTrigger asChild>
        <Button type="button" variant="ghost" className="justify-start self-start px-2">
          <ChevronDown
            aria-hidden="true"
            data-icon="inline-start"
            className={cn("transition-transform", (open || hasErrors) && "rotate-180")}
          />
          {`${BROKER_TEXTS.group} (opcional)`}
        </Button>
      </CollapsibleTrigger>
      <CollapsibleContent className="flex min-w-0 flex-col gap-4">
        <fieldset aria-describedby={sentence ? sentenceId : undefined} className="flex min-w-0 flex-col gap-4">
          <legend className="sr-only">{BROKER_TEXTS.group}</legend>
          {notice}
          <FormField
            control={form.control}
            name="broker"
            label={BROKER_TEXTS.broker}
            optional
            description={brokerage && broker === null ? BROKER_TEXTS.leaves : undefined}
            render={({ field, controlProps }) => (
              <PartnerCombobox
                {...controlProps}
                ref={field.ref}
                typeFirst="broker"
                clearLabel={BROKER_TEXTS.clear}
                value={field.value}
                onChange={(next, record) => changeBroker(next, record?.name ?? null)}
                onBlur={field.onBlur}
              />
            )}
          />
          {paidRemoved ? <WarningNote>{BROKER_TEXTS.paidRemoved}</WarningNote> : null}
          {broker !== null ? (
            <>
              <RadioField
                control={form.control}
                name="rateKind"
                legend={BROKER_TEXTS.rateKind}
                options={RATE_KINDS.map((each) => ({
                  value: each,
                  label: RATE_KIND_TEXTS[each].label,
                  description: RATE_KIND_TEXTS[each].line,
                }))}
                onValueChange={(next) => {
                  if (isRateKind(next)) onAnnounce(RATE_KIND_TEXTS[next].shown);
                }}
                className="md:grid-cols-3"
              />
              {rateKind === "per_sack" ? (
                <FormField
                  control={form.control}
                  name="ratePerSack"
                  label={BROKER_TEXTS.perSack}
                  render={({ field, controlProps }) => (
                    <MoneyInput
                      {...controlProps}
                      ref={field.ref}
                      name={field.name}
                      value={field.value}
                      onChange={field.onChange}
                      onBlur={field.onBlur}
                      suffix={BROKER_TEXTS.per}
                      className="md:max-w-60"
                    />
                  )}
                />
              ) : rateKind === "percentage" ? (
                <FormField
                  control={form.control}
                  name="ratePercent"
                  label={BROKER_TEXTS.percent}
                  render={({ field, controlProps }) => (
                    <PercentInput
                      {...controlProps}
                      ref={field.ref}
                      name={field.name}
                      value={field.value}
                      onChange={field.onChange}
                      onBlur={field.onBlur}
                      className="md:max-w-40"
                    />
                  )}
                />
              ) : (
                <FormField
                  control={form.control}
                  name="rateFixed"
                  label={BROKER_TEXTS.fixed}
                  render={({ field, controlProps }) => (
                    <MoneyInput
                      {...controlProps}
                      ref={field.ref}
                      name={field.name}
                      value={field.value}
                      onChange={field.onChange}
                      onBlur={field.onBlur}
                      className="md:max-w-60"
                    />
                  )}
                />
              )}
              {rateKind === "percentage" && kind === "purchase" ? (
                <RadioField
                  control={form.control}
                  name="brokerBase"
                  legend={BROKER_TEXTS.base}
                  options={[
                    { value: "gross", label: BROKER_TEXTS.gross },
                    { value: "net", label: BROKER_TEXTS.net, description: BROKER_TEXTS.netHelp },
                  ]}
                  className="md:grid-cols-2"
                />
              ) : null}
              {dateLocked && brokerage ? (
                <div className="flex flex-col gap-1">
                  <LabeledValueList>
                    <LabeledValue
                      label={BROKER_TEXTS.dueOn}
                      value={brokerage.due_on ? formatCalendarDate(brokerage.due_on) : null}
                    />
                  </LabeledValueList>
                  <p className="text-sm text-muted-foreground">{BROKER_TEXTS.dateLocked}</p>
                </div>
              ) : (
                <FormField
                  control={form.control}
                  name="brokerDueOn"
                  label={BROKER_TEXTS.dueOn}
                  optional
                  description={BROKER_TEXTS.dueOnHelp}
                  render={({ field, controlProps }) => (
                    <DateInput
                      {...controlProps}
                      ref={field.ref}
                      name={field.name}
                      value={field.value}
                      onChange={field.onChange}
                      onBlur={field.onBlur}
                      className="md:max-w-60"
                    />
                  )}
                />
              )}
              {sentence ? (
                <p id={sentenceId} className="text-sm text-muted-foreground wrap-anywhere">
                  {sentence}
                </p>
              ) : null}
            </>
          ) : null}
        </fieldset>
        <p role="status" aria-live="polite" className="sr-only">
          {polite}
        </p>
      </CollapsibleContent>
    </Collapsible>
  );
}
