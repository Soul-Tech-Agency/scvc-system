"use client";

import { Info, TriangleAlert } from "lucide-react";

import { Money } from "@/components/shared/formatted-values";
import { LabeledValue } from "@/components/shared/labeled-value";
import { PendingButton } from "@/components/shared/pending-button";
import { TextLink } from "@/components/shared/text-link";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { useCan } from "@/lib/account/active-company-context";
import { errorMessage } from "@/lib/api/api-error";
import { formatMoney } from "@/lib/formatters";
import { formatYearMonth } from "@/lib/month";
import { notify } from "@/lib/notify";

import {
  useDeductEmployeeAdvances,
  useEmployeePayment,
  useWaitingAdvances,
  type AdvanceCarry,
  type EmployeePayment,
} from "../api/employee-payments";
import { needsSeveralSalaries, staysOnSalary } from "../lib/employee-payments";
import { employeePaymentPath } from "../lib/paths";
import { advanceOrigins, salaryLineLabel, salaryParts, signedAmount } from "../lib/salary-lines";

export const SALARY_ADVANCE_TEXTS = {
  gross: "Salário bruto",
  advance: "Vale",
  taken: "Descontado do salário",
  deduct: "Descontar",
  deducting: "Descontando…",
  done: "Vale descontado do salário.",
};

export function undeductedText(
  payment: Pick<EmployeePayment, "undeducted_advances" | "title_has_settlements">,
  waiting: number | undefined,
): string {
  const amount = formatMoney(payment.undeducted_advances);
  if (payment.title_has_settlements) {
    return `Há ${amount} de vale não descontado. O salário já tem pagamento e não muda: acerte esse valor à mão.`;
  }
  return waiting
    ? `Há vale não descontado: ${amount}. É um valor só, mesmo que apareça em outro salário deste funcionário: ele sai uma vez, do salário mais antigo que ainda pode mudar.`
    : `Há vale não descontado: ${amount}.`;
}

export function excessText(excess: number): string {
  return `${formatMoney(excess)} deste vale passaram do salário do mês e não foram descontados. Decida com o funcionário como acertar.`;
}

const PARTS_LIST = new Intl.ListFormat("pt-BR", { type: "conjunction" });

export function advanceTakenLabel(month: string): string {
  return `Descontado do salário de ${formatYearMonth(month)}`;
}

export function advanceWaitingText(waiting: number, taken: readonly number[]): string {
  const amount = formatMoney(waiting);
  if (taken.length === 0) return `Falta descontar: ${amount}, a partir do próximo salário.`;
  return `Falta descontar: ${amount}, ${needsSeveralSalaries(waiting, taken) ? "dos próximos salários" : "do próximo salário"}.`;
}

export function advanceStoppedText(month: string, waiting: number): string {
  return `O salário de ${formatYearMonth(month)} foi lançado à mão. Os ${formatMoney(waiting)} que faltavam não serão descontados de outro mês: confira se já saíram dele.`;
}

export function advanceKeptText(kept: AdvanceCarry["deductions"]): string {
  if (kept.length === 1) {
    const [{ amount, month, paid }] = kept;
    const why = paid ? "já foi pago" : "está em mês fechado";
    return `${formatMoney(amount)} foram descontados do salário de ${formatYearMonth(month)}, que ${why} e não muda. Acerte esse valor com o funcionário.`;
  }
  const why = [
    ...(kept.some(({ paid }) => paid) ? ["já foram pagos"] : []),
    ...(kept.some(({ paid }) => !paid) ? ["estão em mês fechado"] : []),
  ].join(" ou ");
  const parts = PARTS_LIST.format(
    kept.map(({ month, amount }) => `${formatMoney(amount)} do salário de ${formatYearMonth(month)}`),
  );
  return `Foram descontados ${parts}, que ${why} e não mudam. Acerte esses valores com o funcionário.`;
}

export function SalaryLines({
  payment,
}: {
  payment: Pick<
    EmployeePayment,
    "amount" | "gross_amount" | "salary_lines" | "reference_month" | "advances_from_other_months"
  >;
}) {
  if (payment.gross_amount === null) return null;
  const { gross, advances } = salaryParts(payment);
  const origins = advanceOrigins(payment);
  return (
    <>
      <LabeledValue label={SALARY_ADVANCE_TEXTS.gross} value={<Money value={payment.gross_amount} />} />
      {payment.salary_lines.map((line, index) => (
        <LabeledValue
          key={index}
          label={salaryLineLabel(line, gross)}
          value={<Money value={signedAmount(line)} />}
        />
      ))}
      {origins.map(({ month, amount }) => (
        <LabeledValue
          key={month}
          label={`${SALARY_ADVANCE_TEXTS.advance} de ${formatYearMonth(month)}`}
          value={<Money value={-amount} />}
        />
      ))}
      {advances === 0 || origins.length > 0 ? null : (
        <LabeledValue label={SALARY_ADVANCE_TEXTS.advance} value={<Money value={-advances} />} />
      )}
    </>
  );
}

function PaymentSalaryLines({ paymentId }: { paymentId: string }) {
  const payment = useEmployeePayment(paymentId);
  return payment.data ? <SalaryLines payment={payment.data} /> : null;
}

export function TitleSalaryLines({ title }: { title: { origin: string; origin_id: string | null } }) {
  const canRead = useCan("employee_payment:read");
  if (!canRead || title.origin !== "employee_payment" || title.origin_id === null) return null;
  return <PaymentSalaryLines paymentId={title.origin_id} />;
}

export function UndeductedAdvances({ payment }: { payment: EmployeePayment }) {
  const canDeduct = useCan("employee_payment:create");
  const deduct = useDeductEmployeeAdvances();
  const waiting = useWaitingAdvances(payment.employee_id, payment.reference_month, {
    enabled: payment.undeducted_advances > 0 && !payment.title_has_settlements,
  });
  if (payment.undeducted_advances === 0) return null;
  return (
    <Alert variant="warning" role="status">
      <TriangleAlert aria-hidden="true" />
      <AlertDescription className="flex flex-col items-start gap-2">
        <p>{undeductedText(payment, waiting)}</p>
        {canDeduct && !payment.title_has_settlements ? (
          <PendingButton
            type="button"
            variant="outline"
            pending={deduct.isPending}
            pendingLabel={SALARY_ADVANCE_TEXTS.deducting}
            onClick={() =>
              deduct.mutate(payment.id, {
                onSuccess: () => notify.success(SALARY_ADVANCE_TEXTS.done),
                onError: (error) => notify.error(errorMessage(error)),
              })
            }
          >
            {SALARY_ADVANCE_TEXTS.deduct}
          </PendingButton>
        ) : null}
      </AlertDescription>
    </Alert>
  );
}

export function AdvanceExcess({ payment }: { payment: Pick<EmployeePayment, "amount" | "deducted_amount" | "status"> }) {
  if (payment.status !== "registered" || payment.deducted_amount === null || payment.deducted_amount >= payment.amount) return null;
  return (
    <Alert variant="info" role="status">
      <Info aria-hidden="true" />
      <AlertDescription>{excessText(payment.amount - payment.deducted_amount)}</AlertDescription>
    </Alert>
  );
}

export function AdvanceTaken({ carry }: { carry: AdvanceCarry }) {
  return carry.deductions.map(({ salary_id, month, amount }) => (
    <LabeledValue
      key={salary_id}
      label={advanceTakenLabel(month)}
      value={<Money value={amount} />}
      action={
        <TextLink href={employeePaymentPath(salary_id)}>{`Ver o salário de ${formatYearMonth(month)}`}</TextLink>
      }
    />
  ));
}

export function AdvanceCarryNotice({ carry, status }: { carry: AdvanceCarry; status: string }) {
  if (status !== "registered") {
    const kept = carry.deductions.filter(staysOnSalary);
    if (kept.length === 0) return null;
    return (
      <Alert variant="warning" role="status">
        <TriangleAlert aria-hidden="true" />
        <AlertDescription>{advanceKeptText(kept)}</AlertDescription>
      </Alert>
    );
  }
  if (carry.waiting_amount === 0) return null;
  return (
    <Alert variant="info" role="status">
      <Info aria-hidden="true" />
      <AlertDescription>
        {carry.stopped_by_month
          ? advanceStoppedText(carry.stopped_by_month, carry.waiting_amount)
          : advanceWaitingText(
              carry.waiting_amount,
              carry.deductions.map(({ amount }) => amount),
            )}
      </AlertDescription>
    </Alert>
  );
}
