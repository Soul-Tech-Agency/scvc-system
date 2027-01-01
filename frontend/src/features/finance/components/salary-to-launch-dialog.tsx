"use client";

import Link from "next/link";
import { useState } from "react";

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
import { SALARY_PART_TEXTS, SalaryChoices, type SalaryPartAnswer } from "./salary-part-dialog";

export function coversWhatIsLeft({ left_amount }: MonthSalary, amount: number): boolean {
  return left_amount !== null && amount >= left_amount;
}

export function needsWholeSalaryConfirm(
  told: MonthSalary | null | undefined,
  now: MonthSalary | null,
  amount: number,
  later: boolean,
): boolean {
  if (!now) return told !== null;
  if (!told) return now.has_advances || (later && coversWhatIsLeft(now, amount));
  return now.has_advances !== told.has_advances || now.advances_amount !== told.advances_amount;
}

function advancesText(month: string, { has_advances, advances_amount }: MonthSalary): string | null {
  if (!has_advances) return null;
  return advances_amount === null
    ? `Há vale de ${formatYearMonth(month)} registrado.`
    : `Há ${formatMoney(advances_amount)} de vale de ${formatYearMonth(month)} registrado.`;
}

function advanceStaysText({ has_advances, advances_amount }: MonthSalary): string | null {
  if (!has_advances) return null;
  return advances_amount === null
    ? "O vale não sai de um salário lançado à mão. Peça o valor já sem ele a quem vê os pagamentos."
    : "O vale não sai de um salário lançado à mão. Digite o valor já sem ele.";
}

const leftText = ({ left_amount }: MonthSalary) =>
  left_amount === null ? null : `Faltam ${formatMoney(left_amount)} a pagar, já sem os vales e os descontos.`;

const notLaunchedText = (month: string) => `O salário automático de ${formatYearMonth(month)} não será lançado.`;

function Paragraphs({ texts }: { texts: readonly (string | null)[] }) {
  return (
    <AlertDialogDescription asChild>
      <div className="flex flex-col items-start gap-2">
        {texts.map((text) => (text ? <p key={text}>{text}</p> : null))}
      </div>
    </AlertDialogDescription>
  );
}

type PartQuestion = { month: string; salary: MonthSalary };

function PartOfSalaryDialog({
  question: { month, salary },
  onAnswer,
}: {
  question: PartQuestion;
  onAnswer: (answer: SalaryPartAnswer | null) => void;
}) {
  const returnFocus = useReturnFocus();
  const monthText = formatYearMonth(month);
  const part =
    salary.left_amount === null
      ? `Fica registrado como Adiantamento (vale) de ${monthText}. O salário automático, se for lançado, desconta só o que couber nele.`
      : `Fica registrado como Adiantamento (vale) de ${monthText} e sai do salário automático, se ele for lançado.`;
  const whole = [notLaunchedText(month), advanceStaysText(salary)].filter(Boolean).join(" ");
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
            {`O salário de ${monthText} ainda não foi lançado. Este pagamento é uma parte dele?`}
          </AlertDialogTitle>
          <Paragraphs texts={[advancesText(month, salary), leftText(salary), "Nada foi registrado ainda."]} />
        </AlertDialogHeader>
        <SalaryChoices
          choices={[
            { answer: "part", label: SALARY_PART_TEXTS.part, text: part },
            { answer: "whole", label: SALARY_PART_TEXTS.whole, text: whole },
          ]}
          onAnswer={onAnswer}
        />
        <AlertDialogFooter>
          <AlertDialogCancel>{SALARY_PART_TEXTS.back}</AlertDialogCancel>
        </AlertDialogFooter>
      </AlertDialogContent>
    </AlertDialog>
  );
}

type OpenBill = { open_amount: number; href: string | null };
type WholeQuestion = {
  month: string;
  amount: number;
  salary: MonthSalary | null;
  bill: OpenBill | null;
  changed: boolean;
};

function wholeTexts({ month, amount, salary, bill, changed }: WholeQuestion) {
  const monthText = formatYearMonth(month);
  const title = `Registrar o salário inteiro de ${monthText}?`;
  const changedText = changed ? `O vale de ${monthText} mudou desde a sua resposta.` : null;
  if (bill) {
    return {
      title,
      texts: [
        changedText,
        salary ? advancesText(month, salary) : `Não foi possível conferir se há outro vale de ${monthText}.`,
        `O vale já foi descontado do salário lançado automaticamente, que tem ${formatMoney(bill.open_amount)} em aberto. ${
          amount > bill.open_amount
            ? "O valor digitado é maior: se for o salário cheio, o vale será pago outra vez."
            : "É o mesmo valor digitado."
        }`,
        bill.href ? "Para pagar o salário, abra a conta e dê baixa." : "Para pagar o salário, peça a quem dá baixa em Contas a pagar.",
        "Se você registrar assim mesmo, o salário lançado automaticamente será cancelado.",
      ],
      confirm: "Registrar assim mesmo",
    };
  }
  if (!salary) {
    return {
      title: `Não foi possível conferir se há vale de ${monthText}. Registrar assim mesmo?`,
      texts: [
        "O vale não sai de um salário lançado à mão.",
        `Se o salário automático de ${monthText} ainda não foi lançado, ele não será mais.`,
        "Nada foi registrado ainda.",
      ],
      confirm: "Registrar",
    };
  }
  return {
    title,
    texts: [
      changedText,
      advancesText(month, salary) ?? (changed ? `Não há mais vale de ${monthText} registrado.` : null),
      leftText(salary),
      coversWhatIsLeft(salary, amount) ? "O valor digitado paga ou passa do que falta." : null,
      advanceStaysText(salary),
      salary.will_launch ? notLaunchedText(month) : null,
    ],
    confirm: "Registrar o salário inteiro",
  };
}

function WholeSalaryDialog({
  question,
  onAnswer,
}: {
  question: WholeQuestion;
  onAnswer: (confirmed: boolean) => void;
}) {
  const returnFocus = useReturnFocus();
  const { title, texts, confirm } = wholeTexts(question);
  const billHref = question.bill?.href;
  return (
    <AlertDialog
      open
      onOpenChange={(next) => {
        if (!next) onAnswer(false);
      }}
    >
      <AlertDialogContent onOpenAutoFocus={returnFocus.onOpenAutoFocus} onCloseAutoFocus={returnFocus.onCloseAutoFocus}>
        <AlertDialogHeader>
          <AlertDialogTitle>{title}</AlertDialogTitle>
          <Paragraphs texts={texts} />
        </AlertDialogHeader>
        {billHref ? (
          <Button asChild className="self-start max-sm:w-full">
            <Link href={billHref} onClick={() => onAnswer(false)}>
              {SALARY_PART_TEXTS.openBill}
            </Link>
          </Button>
        ) : null}
        <AlertDialogFooter>
          <AlertDialogCancel>{SALARY_PART_TEXTS.back}</AlertDialogCancel>
          <Button type="button" variant={question.bill ? "outline" : "default"} onClick={() => onAnswer(true)}>
            {confirm}
          </Button>
        </AlertDialogFooter>
      </AlertDialogContent>
    </AlertDialog>
  );
}

function useQuestion<Question, Answer>() {
  const [asked, setAsked] = useState<{ question: Question; resolve: (answer: Answer) => void } | null>(null);
  return {
    question: asked?.question ?? null,
    ask: (question: Question) => new Promise<Answer>((resolve) => setAsked({ question, resolve })),
    answer: (value: Answer) => {
      asked?.resolve(value);
      setAsked(null);
    },
  };
}

export function useSalaryToLaunchQuestion() {
  const part = useQuestion<PartQuestion, SalaryPartAnswer | null>();
  const whole = useQuestion<WholeQuestion, boolean>();
  return {
    ask: part.ask,
    confirmWhole: whole.ask,
    dialog: (
      <>
        {part.question ? <PartOfSalaryDialog question={part.question} onAnswer={part.answer} /> : null}
        {whole.question ? <WholeSalaryDialog question={whole.question} onAnswer={whole.answer} /> : null}
      </>
    ),
  };
}
