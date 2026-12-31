"use client";

import { useId, useState } from "react";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { DateInput } from "@/components/shared/date-input";
import { Field, FieldLabel } from "@/components/ui/field";
import { RadioGroup, RadioGroupItem } from "@/components/ui/radio-group";

import type { ContractBrokerage, BrokerageBody } from "../api/contracts";
import { rateTerms } from "../lib/brokerage";
import { isCalendarDate } from "@/lib/validators";

export const BROKER_CHOICE_TEXTS = {
  broker: "Trocar ou corrigir o corretor?",
  rate: "A nova comissão vale para quais cargas?",
  text: "Escolha uma opção para salvar.",
  replace: (name: string) => `Troca: ${name} fica com o que já é dele, e o novo corretor vale para as cargas com data a partir de hoje.`,
  replaceFixed: (name: string) => `Troca: o valor fixo de ${name} continua devido, e o novo é devido também.`,
  correct: "Correção do cadastro: tudo o que ainda não foi pago passa para o novo corretor.",
  newLoads: "Só para as cargas com data a partir de hoje",
  newLoadsFixed: (name: string) => `Só para as cargas com data a partir de hoje: o valor fixo de ${name} continua devido por inteiro.`,
  previousDate: (name: string) => `Data de pagamento a ${name}`,
  previousDateHint: "Ainda não há data para o que ele já ganhou. Sem comissão ganha, a data não é usada.",
  unpaid: "Também para as antigas ainda não pagas",
  confirm: "Continuar",
};

export type AppliesTo = "new_loads" | "unpaid";
export type BrokerChoice = "broker" | "rate";

export function brokerChoice(current: ContractBrokerage, next: BrokerageBody): BrokerChoice | null {
  if (current.title_has_settlements) return null;
  if (current.commissions_total === 0 && rateTerms(current.rate)?.kind !== "percentage") return null;
  if (next.broker_id && next.broker_id !== current.broker_id) return "broker";
  const changesRate = next.rate !== undefined || next.on_net !== undefined;
  const staysFixed = rateTerms(current.rate)?.kind === "fixed" && next.rate?.kind === "fixed";
  return changesRate && !staysFixed ? "rate" : null;
}

export function BrokerChoiceDialog({
  brokerage,
  name,
  choice,
  onAnswer,
}: {
  brokerage: ContractBrokerage;
  name: string;
  choice: BrokerChoice;
  onAnswer: (answer: AppliesTo | null, previousDueOn?: string) => void;
}) {
  const id = useId();
  const [selected, setSelected] = useState<AppliesTo | "">("");
  const [date, setDate] = useState("");
  const fixed = rateTerms(brokerage.rate)?.kind === "fixed";
  const replace = fixed ? BROKER_CHOICE_TEXTS.replaceFixed : BROKER_CHOICE_TEXTS.replace;
  const needsDate = selected === "new_loads" && !brokerage.due_on;
  const hasEarned = Boolean(brokerage.commissions_total);
  const dateReady = isCalendarDate(date) || (date === "" && !hasEarned);
  const options: [AppliesTo, string][] =
    choice === "broker"
      ? [
          ["new_loads", replace(name)],
          ["unpaid", BROKER_CHOICE_TEXTS.correct],
        ]
      : [
          ["new_loads", fixed ? BROKER_CHOICE_TEXTS.newLoadsFixed(name) : BROKER_CHOICE_TEXTS.newLoads],
          ["unpaid", BROKER_CHOICE_TEXTS.unpaid],
        ];

  return (
    <ConfirmDialog
      open
      onOpenChange={(next) => {
        if (!next) onAnswer(null);
      }}
      title={BROKER_CHOICE_TEXTS[choice]}
      description={BROKER_CHOICE_TEXTS.text}
      confirmLabel={BROKER_CHOICE_TEXTS.confirm}
      variant="default"
      confirmDisabled={selected === "" || (needsDate && !dateReady)}
      notice={
        <div className="flex flex-col gap-3">
          <RadioGroup
            aria-label={BROKER_CHOICE_TEXTS[choice]}
            value={selected}
            onValueChange={(value) => setSelected(value as AppliesTo)}
          >
            {options.map(([value, label]) => (
              <label key={value} htmlFor={`${id}-${value}`} className="flex min-h-11 items-center gap-2 text-sm">
                <RadioGroupItem id={`${id}-${value}`} value={value} />
                {label}
              </label>
            ))}
          </RadioGroup>
          {needsDate ? (
            <Field>
              <FieldLabel htmlFor={`${id}-date`}>{BROKER_CHOICE_TEXTS.previousDate(name)}</FieldLabel>
              <DateInput
                id={`${id}-date`}
                value={date}
                onChange={setDate}
                aria-required={hasEarned}
                aria-describedby={`${id}-date-hint`}
              />
              <p id={`${id}-date-hint`} className="text-sm text-muted-foreground">
                {BROKER_CHOICE_TEXTS.previousDateHint}
              </p>
            </Field>
          ) : null}
        </div>
      }
      onConfirm={() => {
        if (selected !== "") onAnswer(selected, needsDate ? date : undefined);
      }}
    />
  );
}
