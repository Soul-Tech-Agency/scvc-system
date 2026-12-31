"use client";

import { useEffect, useRef, useState } from "react";

import {
  AlertDialog,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
} from "@/components/ui/alert-dialog";
import { Button } from "@/components/ui/button";
import { formatMoney } from "@/lib/formatters";
import { formatYearMonth } from "@/lib/month";
import { useReturnFocus } from "@/lib/use-return-focus";

import type { MonthSalary } from "../api/employee-payments";
import { SALARY_PART_TEXTS, SalaryChoices, advanceNotTakenText, type SalaryPartAnswer } from "./salary-part-dialog";

function toLaunchTexts(month: string, { left_amount, advances_amount, has_advances }: MonthSalary) {
  const monthText = formatYearMonth(month);
  const notTaken =
    advances_amount === null
      ? "Há vale a descontar, que não sai de um salário lançado à mão. Digite o valor já sem ele."
      : advanceNotTakenText(advances_amount);
  const whole = `O salário automático de ${monthText} não será lançado.`;
  return {
    question: `O salário de ${monthText} ainda não foi lançado. Este pagamento é uma parte dele?`,
    confirm: `Registrar o salário inteiro de ${monthText}?`,
    left: left_amount === null ? null : `Faltam ${formatMoney(left_amount)} a pagar, já sem os vales e os descontos.`,
    advances: !has_advances
      ? null
      : advances_amount === null
        ? "Já foi pago vale neste mês."
        : `Já foram pagos ${formatMoney(advances_amount)} como vale neste mês.`,
    notBelow: "O valor digitado paga ou passa do que falta.",
    part:
      left_amount === null
        ? `Fica registrado como Adiantamento (vale) de ${monthText}. O salário automático, se for lançado, desconta só o que couber nele.`
        : `Fica registrado como Adiantamento (vale) de ${monthText} e sai do salário automático, se ele for lançado.`,
    whole,
    wholeChoice: has_advances ? `${whole} ${notTaken}` : whole,
    confirmButton: "Registrar o salário inteiro",
  };
}

type ToLaunchQuestion = { month: string; amount: number; salary: MonthSalary };

function SalaryToLaunchDialog({
  question: { month, amount, salary },
  onAnswer,
}: {
  question: ToLaunchQuestion;
  onAnswer: (answer: SalaryPartAnswer | null) => void;
}) {
  const returnFocus = useReturnFocus();
  const back = useRef<HTMLButtonElement>(null);
  const coversWhatIsLeft = salary.left_amount !== null && amount >= salary.left_amount;
  const [confirming, setConfirming] = useState(coversWhatIsLeft);
  const texts = toLaunchTexts(month, salary);

  useEffect(() => {
    if (confirming) back.current?.focus();
  }, [confirming]);

  return (
    <AlertDialog
      open
      onOpenChange={(next) => {
        if (!next) onAnswer(null);
      }}
    >
      <AlertDialogContent onOpenAutoFocus={returnFocus.onOpenAutoFocus} onCloseAutoFocus={returnFocus.onCloseAutoFocus}>
        <AlertDialogHeader>
          <AlertDialogTitle>{confirming ? texts.confirm : texts.question}</AlertDialogTitle>
          <AlertDialogDescription asChild>
            <div className="flex flex-col items-start gap-2">
              {texts.advances ? <p>{texts.advances}</p> : null}
              {texts.left ? <p>{texts.left}</p> : null}
              {coversWhatIsLeft ? <p>{texts.notBelow}</p> : null}
              <p>{confirming ? texts.whole : "Nada foi registrado ainda."}</p>
            </div>
          </AlertDialogDescription>
        </AlertDialogHeader>
        {confirming ? null : (
          <SalaryChoices
            choices={[
              { answer: "part", label: SALARY_PART_TEXTS.part, text: texts.part },
              { answer: "whole", label: SALARY_PART_TEXTS.whole, text: texts.wholeChoice },
            ]}
            onAnswer={(answer) => {
              if (answer === "whole" && salary.has_advances) setConfirming(true);
              else onAnswer(answer);
            }}
          />
        )}
        <AlertDialogFooter>
          <AlertDialogCancel ref={back}>{SALARY_PART_TEXTS.back}</AlertDialogCancel>
          {confirming ? (
            <Button type="button" onClick={() => onAnswer("whole")}>
              {texts.confirmButton}
            </Button>
          ) : null}
        </AlertDialogFooter>
      </AlertDialogContent>
    </AlertDialog>
  );
}

export function useSalaryToLaunchQuestion() {
  const [asked, setAsked] = useState<{
    question: ToLaunchQuestion;
    resolve: (answer: SalaryPartAnswer | null) => void;
  } | null>(null);
  const answer = (value: SalaryPartAnswer | null) => {
    asked?.resolve(value);
    setAsked(null);
  };
  const ask = (question: ToLaunchQuestion) =>
    new Promise<SalaryPartAnswer | null>((resolve) => setAsked({ question, resolve }));
  return { ask, dialog: asked ? <SalaryToLaunchDialog question={asked.question} onAnswer={answer} /> : null };
}
