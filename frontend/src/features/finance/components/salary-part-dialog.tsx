"use client";

import { Fragment, useId, useState } from "react";

import { TextLink } from "@/components/shared/text-link";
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

import {
  isPartlyPaid,
  useAdvancesBeforeLaunch,
  useAdvancesStoppedBySalary,
  type OpenSalary,
} from "../api/employee-payments";

export const SALARY_PART_TEXTS = {
  part: "É uma parte",
  whole: "É o salário inteiro",
  other: "É outro pagamento",
  back: "Voltar",
  stays: "Depois de pago em parte, o salário não muda mais: vale e aumento são acertados à mão.",
  payLater: "Dê baixa só do valor pago na conta do salário. O resto continua em aberto.",
  openBill: "Abrir a conta do salário",
  settles: "O salário fica pago por inteiro.",
  notesLost: "A observação que você escreveu não fica guardada na baixa.",
  askWhoPays:
    "O salário deste mês pode já estar em Contas a pagar. Se for só uma parte do salário, peça a quem dá baixa em Contas a pagar.",
};

export function notLaunchedTexts(month: string) {
  const monthText = formatYearMonth(month);
  return {
    title: `O salário de ${monthText} ainda não foi lançado. Este pagamento é uma parte dele?`,
    help: "Nada foi registrado ainda.",
    part: `Fica registrado como Adiantamento (vale) de ${monthText} e sai do salário quando ele for lançado.`,
    whole: `O salário automático de ${monthText} não será lançado.`,
  };
}

export function salaryPartDone(month: string, left: number | null): string {
  if (left === null) return "Baixa feita.";
  return left === 0
    ? `Baixa feita. O salário de ${formatYearMonth(month)} está pago.`
    : `Baixa feita. Faltam ${formatMoney(left)} do salário de ${formatYearMonth(month)}.`;
}

export function advanceNotTakenText(amount: number): string {
  return `Há ${formatMoney(amount)} de vale a descontar, que não sai de um salário lançado à mão. Digite o valor já sem ele.`;
}

export type SalaryPartAnswer = "part" | "whole";

export type SalaryPartQuestion = {
  employeeId: string;
  month: string;
  amount: number;
  salary: OpenSalary | null;
  notLaunched: boolean;
  canSettle: boolean;
  paysHere: boolean;
  hasNotes: boolean;
  billHref: string | null;
};

function SalaryPartDialog({
  question: { employeeId, month, amount, salary, notLaunched, canSettle, paysHere, hasNotes, billHref },
  onAnswer,
}: {
  question: SalaryPartQuestion;
  onAnswer: (answer: SalaryPartAnswer | null) => void;
}) {
  const id = useId();
  const returnFocus = useReturnFocus();
  const monthText = formatYearMonth(month);
  const shown = canSettle ? salary : null;
  const stopped = useAdvancesStoppedBySalary(employeeId, month, { enabled: shown !== null });
  const toTake = useAdvancesBeforeLaunch(employeeId, month, { enabled: notLaunched });
  const partlyPaid = salary !== null && isPartlyPaid(salary);
  const wholeLabel = partlyPaid ? SALARY_PART_TEXTS.other : SALARY_PART_TEXTS.whole;
  const launchTexts = notLaunchedTexts(month);
  const choices: { answer: SalaryPartAnswer; label: string; text: string }[] = notLaunched
    ? [
        { answer: "part", label: SALARY_PART_TEXTS.part, text: launchTexts.part },
        {
          answer: "whole",
          label: SALARY_PART_TEXTS.whole,
          text: toTake ? `${launchTexts.whole} ${advanceNotTakenText(toTake)}` : launchTexts.whole,
        },
      ]
    : [];
  if (shown && paysHere) {
    const left = shown.open_amount - amount;
    const rest = left === 0 ? SALARY_PART_TEXTS.settles : `Faltarão ${formatMoney(left)}.`;
    choices.push({
      answer: "part",
      label: SALARY_PART_TEXTS.part,
      text: hasNotes ? `${rest} ${SALARY_PART_TEXTS.notesLost}` : rest,
    });
  }
  if (shown) {
    const effect = partlyPaid
      ? `O salário de ${monthText} passa a ter ${formatMoney(amount)} a mais do que os ${formatMoney(shown.amount)} já lançados.`
      : `O salário lançado automaticamente, de ${formatMoney(shown.amount)}, será cancelado e ${formatMoney(shown.amount - amount)} deixam de aparecer em Contas a pagar.`;
    choices.push({
      answer: "whole",
      label: wholeLabel,
      text: stopped ? `${effect} ${advanceNotTakenText(stopped)}` : effect,
    });
  }

  return (
    <AlertDialog
      open
      onOpenChange={(next) => {
        if (!next) onAnswer(null);
      }}
    >
      <AlertDialogContent onOpenAutoFocus={returnFocus.onOpenAutoFocus} onCloseAutoFocus={returnFocus.onCloseAutoFocus}>
        <AlertDialogHeader>
          <AlertDialogTitle>
            {notLaunched
              ? launchTexts.title
              : shown
                ? `O salário de ${monthText} tem ${formatMoney(shown.open_amount)} em aberto. Este pagamento é uma parte dele?`
                : `Este pagamento é uma parte do salário de ${monthText}?`}
          </AlertDialogTitle>
          <AlertDialogDescription asChild>
            <div className="flex flex-col items-start gap-2">
              <p>
                {notLaunched ? launchTexts.help : shown ? SALARY_PART_TEXTS.stays : SALARY_PART_TEXTS.askWhoPays}
              </p>
              {shown && !paysHere ? <p>{SALARY_PART_TEXTS.payLater}</p> : null}
              {shown && !paysHere && billHref ? (
                <TextLink href={billHref} onClick={() => onAnswer(null)}>
                  {SALARY_PART_TEXTS.openBill}
                </TextLink>
              ) : null}
            </div>
          </AlertDialogDescription>
        </AlertDialogHeader>
        {choices.length > 0 ? (
          <div className="grid gap-x-4 gap-y-2 sm:grid-cols-[auto_minmax(0,1fr)] sm:items-center">
            {choices.map(({ answer, label, text }) => (
              <Fragment key={answer}>
                <Button
                  type="button"
                  variant="secondary"
                  aria-describedby={`${id}-${answer}`}
                  onClick={() => onAnswer(answer)}
                >
                  {label}
                </Button>
                <p id={`${id}-${answer}`} className="text-sm text-muted-foreground max-sm:mb-2">
                  {text}
                </p>
              </Fragment>
            ))}
          </div>
        ) : null}
        <AlertDialogFooter>
          <AlertDialogCancel>{SALARY_PART_TEXTS.back}</AlertDialogCancel>
          {choices.length > 0 ? null : (
            <Button type="button" onClick={() => onAnswer("whole")}>
              {wholeLabel}
            </Button>
          )}
        </AlertDialogFooter>
      </AlertDialogContent>
    </AlertDialog>
  );
}

export function useSalaryPartQuestion() {
  const [asked, setAsked] = useState<{
    question: SalaryPartQuestion;
    resolve: (answer: SalaryPartAnswer | null) => void;
  } | null>(null);
  const answer = (value: SalaryPartAnswer | null) => {
    asked?.resolve(value);
    setAsked(null);
  };
  const ask = (question: SalaryPartQuestion) =>
    new Promise<SalaryPartAnswer | null>((resolve) => setAsked({ question, resolve }));
  return { ask, dialog: asked ? <SalaryPartDialog question={asked.question} onAnswer={answer} /> : null };
}
