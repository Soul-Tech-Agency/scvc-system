"use client";

import { useQuery } from "@tanstack/react-query";
import { useState } from "react";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { ErrorAlert } from "@/components/shared/error-state";
import { RadioGroup, RadioGroupItem } from "@/components/ui/radio-group";
import { ApiError, errorMessage } from "@/lib/api/api-error";
import { formatMoney } from "@/lib/formatters";

import { useCommissions } from "../api/commissions";
import type { ContractBrokerage } from "../api/contracts";
import { titleQueryOptions, type TitleWithPaymentAccount } from "../api/titles";
import { LEFTOVER_BY_RATE_OFFERED } from "../lib/brokerage";

export const LEFTOVER_TEXTS = {
  title: "O corretor já recebeu parte",
  loading: "Carregando…",
  legend: "O que fazer com o que falta",
  pay: "Pagar ao corretor atual",
  drop: "Não pagar",
  pass: "Passar para o novo corretor",
  staysHis: "Ele continua com esse valor.",
  earned: "Vale só para o que já foi ganho.",
  nextLoads: "O corretor novo recebe a comissão dele nas cargas com data a partir de hoje.",
  reason: "Motivo",
  reasonRequired: "Informe o motivo.",
  changed: "O valor que falta mudou enquanto você escolhia. Confira e continue.",
  confirm: "Continuar",
};

export function leftoverText(name: string, open: number): string {
  return `${name} ainda tem ${formatMoney(open)} a receber neste contrato.`;
}

export function passedText(open: number, commission: string): string {
  return `O corretor novo recebe ${formatMoney(open)} além da comissão dele: ${commission}.`;
}

export function waitingText(name: string, asks: boolean): string {
  return asks
    ? "As entregas que esperam preço não estão nesse valor, e a escolha vale também para elas."
    : `As entregas que esperam preço não estão nesse valor e continuam com ${name}.`;
}

export function choosesLeftover(brokerage: ContractBrokerage): boolean {
  return brokerage.rate.kind === "fixed" || LEFTOVER_BY_RATE_OFFERED;
}

export type Leftover = { keeps: number; reason: string; passes: number | null } | "keep" | null;

function openOf(bill: TitleWithPaymentAccount): number {
  return bill.installments.reduce((sum, installment) => sum + installment.open, 0);
}

export function BrokerLeftoverDialog({
  brokerage,
  name,
  newCommission,
  onAnswer,
}: {
  brokerage: ContractBrokerage;
  name: string;
  newCommission: string | null;
  onAnswer: (answer: Leftover) => void;
}) {
  const title = useQuery({ ...titleQueryOptions(brokerage.title_id ?? ""), staleTime: 0, networkMode: "always" });
  const waiting = useCommissions(
    { brokerage_id: brokerage.id, status: "pending", per_page: 1 },
    { enabled: brokerage.rate.kind === "percentage" },
  );
  const [choice, setChoice] = useState("pay");
  const bill = title.isSuccess && title.isFetchedAfterMount && !waiting.isLoading ? title.data : null;
  const open = bill ? openOf(bill) : null;
  const fixed = brokerage.rate.kind === "fixed";
  const replacing = newCommission !== null;
  const options = [
    ["pay", LEFTOVER_TEXTS.pay],
    ["drop", LEFTOVER_TEXTS.drop],
    ...(replacing ? [["pass", LEFTOVER_TEXTS.pass]] : []),
  ];
  const asks = Boolean(open) && choosesLeftover(brokerage);
  const reduces = asks && choice !== "pay";
  const text = (value: number) =>
    [
      leftoverText(name, value),
      ...(value > 0 && !asks ? [LEFTOVER_TEXTS.staysHis] : []),
      ...(waiting.data?.meta.total ? [waitingText(name, asks)] : []),
    ].join(" ");

  return (
    <ConfirmDialog
      open
      onOpenChange={(next) => {
        if (!next) onAnswer(null);
      }}
      title={LEFTOVER_TEXTS.title}
      description={
        title.isError ? "" : <span role="status">{open === null ? LEFTOVER_TEXTS.loading : text(open)}</span>
      }
      confirmLabel={LEFTOVER_TEXTS.confirm}
      variant="default"
      confirmDisabled={open === null}
      reason={reduces ? { label: LEFTOVER_TEXTS.reason, required: LEFTOVER_TEXTS.reasonRequired } : undefined}
      notice={
        title.isError ? (
          <ErrorAlert message={errorMessage(title.error)} onRetry={() => void title.refetch()} />
        ) : asks && open ? (
          <div className="flex flex-col gap-3">
            <RadioGroup aria-label={LEFTOVER_TEXTS.legend} value={choice} onValueChange={setChoice}>
              {options.map(([value, label]) => (
                <label key={value} className="flex min-h-11 items-center gap-2 text-sm">
                  <RadioGroupItem value={value} />
                  {label}
                </label>
              ))}
            </RadioGroup>
            <div aria-live="polite" className="flex flex-col gap-1 text-sm">
              {fixed ? null : (
                <p>{replacing ? `${LEFTOVER_TEXTS.earned} ${LEFTOVER_TEXTS.nextLoads}` : LEFTOVER_TEXTS.earned}</p>
              )}
              {fixed && newCommission !== null && choice === "pass" ? <p>{passedText(open, newCommission)}</p> : null}
            </div>
          </div>
        ) : null
      }
      codes={["conflict"]}
      onConfirm={async (reason) => {
        if (!bill || !open || !asks || (!fixed && !reduces)) return onAnswer("keep");
        if (!reduces) return onAnswer({ keeps: bill.amount, reason: LEFTOVER_TEXTS.pay, passes: null });
        const { data: now = bill, error } = await title.refetch();
        if (error) throw error;
        if (now.amount !== bill.amount || openOf(now) !== open) {
          throw new ApiError({ status: 409, code: "conflict", message: LEFTOVER_TEXTS.changed });
        }
        onAnswer({ keeps: bill.amount - open, reason, passes: choice === "pass" ? open : null });
      }}
    />
  );
}
