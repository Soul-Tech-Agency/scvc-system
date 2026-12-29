"use client";

import { useEffect, useRef, useState } from "react";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { ApiError, isApiError } from "@/lib/api/api-error";
import { isLostAnswer } from "@/lib/api/register-key";
import { formatQuantity } from "@/lib/units";

import { CONFIRM_FROM_NET_GRAMS } from "../schemas/harvest-record-schema";

export const HARVEST_NOT_CONFIRMED = "harvest_not_confirmed";

const FLAG_BY_CODE = {
  weight_confirmation_required: "weight_confirmed",
  ticket_code_confirmation_required: "ticket_code_confirmed",
} as const;

type Flag = (typeof FLAG_BY_CODE)[keyof typeof FLAG_BY_CODE];
export type HarvestConfirmations = Partial<Record<Flag, true>>;
type Question = { title: string; description: string };

function weightQuestion(netGrams: number): Question {
  return {
    title: `Confirmar o peso líquido de ${formatQuantity(netGrams, "kg")}?`,
    description: `São ${formatQuantity(netGrams, "sc")}. O peso é de 60.000 kg ou mais. Confira se você não digitou um número a mais. O limite é 100.000 kg.`,
  };
}

function flagAskedBy(error: unknown): Flag | null {
  if (!isApiError(error) || !(error.code in FLAG_BY_CODE)) return null;
  return FLAG_BY_CODE[error.code as keyof typeof FLAG_BY_CODE];
}

type Save<T> = {
  typed: string;
  netGrams: number;
  netChanged: boolean;
  send: (confirmations: HarvestConfirmations) => Promise<T>;
};

export function useHarvestConfirm(confirmLabel: string) {
  const [question, setQuestion] = useState<Question | null>(null);
  const [open, setOpen] = useState(false);
  const answer = useRef<(yes: boolean) => void>(() => undefined);
  const confirmed = useRef<{ typed: string; flags: HarvestConfirmations } | null>(null);
  const mounted = useRef(false);

  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
    };
  }, []);

  const ask = async (next: Question) => {
    const yes = await new Promise<boolean>((resolve) => {
      answer.current = resolve;
      setQuestion(next);
      setOpen(true);
    });
    if (!yes) throw new ApiError({ status: 0, code: HARVEST_NOT_CONFIRMED, message: "" });
  };

  const save = async <T,>({ typed, netGrams, netChanged, send }: Save<T>): Promise<T> => {
    let flags: HarvestConfirmations = confirmed.current?.typed === typed ? confirmed.current.flags : {};
    const confirm = async (flag: Flag, next: Question) => {
      await ask(next);
      flags = { ...flags, [flag]: true };
      confirmed.current = { typed, flags };
    };
    if (netChanged && netGrams >= CONFIRM_FROM_NET_GRAMS && !flags.weight_confirmed) {
      await confirm("weight_confirmed", weightQuestion(netGrams));
    }
    for (;;) {
      try {
        const saved = await send(flags);
        confirmed.current = null;
        return saved;
      } catch (error) {
        if (!isLostAnswer(error)) confirmed.current = null;
        const flag = flagAskedBy(error);
        if (flag === null || flags[flag] || !mounted.current) throw error;
        await confirm(
          flag,
          flag === "weight_confirmed"
            ? weightQuestion(netGrams)
            : { title: "Este ticket já está em outra colheita", description: (error as ApiError).message },
        );
      }
    }
  };

  const settle = (yes: boolean) => {
    setOpen(false);
    answer.current(yes);
  };

  const dialog = (
    <ConfirmDialog
      open={open}
      onOpenChange={(next) => {
        if (!next) settle(false);
      }}
      title={question?.title ?? ""}
      description={question?.description ?? ""}
      confirmLabel={confirmLabel}
      cancelLabel="Voltar"
      variant="default"
      onConfirm={() => settle(true)}
    />
  );

  return { save, dialog };
}
