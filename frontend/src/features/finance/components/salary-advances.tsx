"use client";

import { Info, TriangleAlert } from "lucide-react";

import { Money } from "@/components/shared/formatted-values";
import { LabeledValue } from "@/components/shared/labeled-value";
import { PendingButton } from "@/components/shared/pending-button";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { useCan } from "@/lib/account/active-company-context";
import { errorMessage } from "@/lib/api/api-error";
import { formatMoney } from "@/lib/formatters";
import { notify } from "@/lib/notify";

import { useDeductEmployeeAdvances, useEmployeePayment, type EmployeePayment } from "../api/employee-payments";
import { salaryParts, signedAmount } from "../lib/salary-lines";

export const SALARY_ADVANCE_TEXTS = {
  gross: "Salário bruto",
  advance: "Vale",
  taken: "Descontado do salário",
  deduct: "Descontar",
  deducting: "Descontando…",
  done: "Vale descontado do salário.",
};

export function undeductedText(payment: Pick<EmployeePayment, "undeducted_advances" | "title_has_settlements">): string {
  const amount = formatMoney(payment.undeducted_advances);
  return payment.title_has_settlements
    ? `Há ${amount} de vale deste mês não descontado. O salário já tem pagamento e não muda: acerte esse valor à mão.`
    : `Há vale deste mês não descontado: ${amount}.`;
}

export function excessText(excess: number): string {
  return `${formatMoney(excess)} deste vale passaram do salário do mês e não foram descontados. Decida com o funcionário como acertar.`;
}

export function SalaryLines({ payment }: { payment: Pick<EmployeePayment, "amount" | "gross_amount" | "salary_lines"> }) {
  if (payment.gross_amount === null) return null;
  const { advances } = salaryParts(payment);
  return (
    <>
      <LabeledValue label={SALARY_ADVANCE_TEXTS.gross} value={<Money value={payment.gross_amount} />} />
      {payment.salary_lines.map((line, index) => (
        <LabeledValue
          key={index}
          label={line.notes ? `${line.name} (${line.notes})` : line.name}
          value={<Money value={signedAmount(line)} />}
        />
      ))}
      {advances === 0 ? null : (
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
  if (payment.undeducted_advances === 0) return null;
  return (
    <Alert variant="warning" role="status">
      <TriangleAlert aria-hidden="true" />
      <AlertDescription className="flex flex-col items-start gap-2">
        <p>{undeductedText(payment)}</p>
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
