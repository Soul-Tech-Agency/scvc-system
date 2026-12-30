"use client";

import { useQuery } from "@tanstack/react-query";
import { useId, useState } from "react";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { Field, FieldLabel } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { RadioGroup, RadioGroupItem } from "@/components/ui/radio-group";
import { formatMoney } from "@/lib/formatters";

import type { ContractBrokerage } from "../api/contracts";
import { titleQueryOptions } from "../api/titles";
import { rateTerms } from "../lib/brokerage";

export const LEFTOVER_TEXTS = {
  title: "O corretor já recebeu parte",
  legend: "O que fazer com o que falta",
  pay: "Pagar ao corretor atual",
  drop: "Não pagar",
  pass: "Passar para o novo corretor",
  reason: "Motivo",
  confirm: "Continuar",
};

export function leftoverText(name: string, open: number): string {
  return `${name} ainda tem ${formatMoney(open)} a receber neste contrato.`;
}

/** `keeps` is what stays with the old broker; `passes`, what the new one receives instead. */
export type Leftover = { keeps: number; reason: string; passes: number | null } | "keep" | null;

export function BrokerLeftoverDialog({
  brokerage,
  name,
  replacing,
  onAnswer,
}: {
  brokerage: ContractBrokerage;
  name: string;
  replacing: boolean;
  onAnswer: (answer: Leftover) => void;
}) {
  const id = useId();
  const title = useQuery(titleQueryOptions(brokerage.title_id ?? ""));
  const open = title.data?.installments.reduce((sum, installment) => sum + installment.open, 0) ?? null;
  const terms = rateTerms(brokerage.rate);
  const total = terms?.kind === "fixed" ? terms.cents : null;
  const [choice, setChoice] = useState("pay");
  const [reason, setReason] = useState("");
  const options = [
    ["pay", LEFTOVER_TEXTS.pay],
    ["drop", LEFTOVER_TEXTS.drop],
    ...(replacing ? [["pass", LEFTOVER_TEXTS.pass]] : []),
  ];
  const reduces = total !== null && choice !== "pay";

  return (
    <ConfirmDialog
      open
      onOpenChange={(next) => {
        if (!next) onAnswer(null);
      }}
      title={LEFTOVER_TEXTS.title}
      description={open === null ? "Carregando…" : leftoverText(name, open)}
      confirmLabel={LEFTOVER_TEXTS.confirm}
      variant="default"
      confirmDisabled={open === null || (reduces && reason.trim() === "")}
      notice={
        total !== null && open !== null && open > 0 ? (
          <div className="flex flex-col gap-3">
            <RadioGroup aria-label={LEFTOVER_TEXTS.legend} value={choice} onValueChange={setChoice}>
              {options.map(([value, label]) => (
                <label key={value} className="flex min-h-11 items-center gap-2 text-sm">
                  <RadioGroupItem value={value} />
                  {label}
                </label>
              ))}
            </RadioGroup>
            {reduces ? (
              <Field>
                <FieldLabel htmlFor={id}>{LEFTOVER_TEXTS.reason}</FieldLabel>
                <Input id={id} value={reason} maxLength={500} onChange={(event) => setReason(event.target.value)} />
              </Field>
            ) : null}
          </div>
        ) : null
      }
      onConfirm={() => {
        if (open === null || total === null || open === 0) return onAnswer("keep");
        if (!reduces) return onAnswer({ keeps: total, reason: LEFTOVER_TEXTS.pay, passes: null });
        onAnswer({ keeps: total - open, reason: reason.trim(), passes: choice === "pass" ? open : null });
      }}
    />
  );
}
