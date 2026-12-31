"use client";

import { useQuery } from "@tanstack/react-query";
import type { ReactNode } from "react";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { ErrorAlert } from "@/components/shared/error-state";
import { Skeleton } from "@/components/ui/skeleton";
import { useCan, useIsOwner } from "@/lib/account/active-company-context";
import { isApiError } from "@/lib/api/api-error";
import { formatMoney } from "@/lib/formatters";
import { formatYearMonth } from "@/lib/month";
import { notify } from "@/lib/notify";

import {
  employeePaymentQueryOptions,
  useCancelEmployeePayment,
  type AdvanceCarry,
  type EmployeePayment,
} from "../api/employee-payments";
import { REMOVED_EMPLOYEE_LABEL, employeePaymentKindLabel, staysOnSalary } from "../lib/employee-payments";
import { titleHref } from "../lib/paths";
import { useSettlementAdvice } from "../lib/settlement-advice";
import { PERIOD_CLOSED, errorMonth } from "../period-close/lib/errors";
import { closeMonthPath } from "../period-close/lib/paths";
import { LOCK_TEXTS } from "../period-close/lib/texts";
import { TextLink } from "@/components/shared/text-link";

type AdvancePart = AdvanceCarry["deductions"][number];

export const CANCEL_EMPLOYEE_PAYMENT_TEXTS = {
  description:
    "O pagamento fica como Cancelado e a conta a pagar dele é removida. Se o mês estiver fechado, o dono precisa reabrir antes. Depois, se a conta já tem baixa, estorne a baixa e cancele o pagamento.",
  advance:
    "Se este vale foi descontado do salário do mês, o valor volta para o salário. Se o salário já tem pagamento, ele não muda.",
  changes: "Muda",
  changed: ({ month, amount }: AdvancePart) => `${formatYearMonth(month)}: ${formatMoney(amount)} voltam para o salário`,
  keeps: "Não muda",
  kept: ({ month, amount, paid }: AdvancePart) =>
    `${formatYearMonth(month)}, ${paid ? "já pago" : "mês fechado"}: ${formatMoney(amount)} a acertar com o funcionário`,
  monthsLoading: "Carregando os meses deste vale…",
  monthsFailed: "Não foi possível ver os meses deste vale.",
  confirm: "Cancelar pagamento",
  pending: "Cancelando…",
  dismiss: "Voltar",
  done: "Pagamento cancelado.",
  already: "Esse pagamento já tinha sido cancelado.",
  seeTitle: "Ver a conta a pagar",
};

type Target = Pick<EmployeePayment, "id" | "kind" | "employee_name" | "reference_month" | "title_id" | "advance_carry">;

export function cancelPaymentTitle(payment: Target): string {
  const name = payment.employee_name ?? REMOVED_EMPLOYEE_LABEL;
  if (payment.kind === "daily_wage") {
    return `Cancelar as diárias de ${formatYearMonth(payment.reference_month)} de ${name}?`;
  }
  return `Cancelar o pagamento de ${employeePaymentKindLabel(payment.kind)} de ${name}?`;
}

function SettledHint({ titleId }: { titleId: string | null }) {
  const canSeeTitles = useCan("title:read");
  if (!canSeeTitles || !titleId) return null;
  return (
    <TextLink href={titleHref(titleId, "payable")} className="mt-1 inline-block">
      {CANCEL_EMPLOYEE_PAYMENT_TEXTS.seeTitle}
    </TextLink>
  );
}

function AdvanceMonths({ deductions }: Pick<AdvanceCarry, "deductions">) {
  const groups = [
    {
      title: CANCEL_EMPLOYEE_PAYMENT_TEXTS.changes,
      text: CANCEL_EMPLOYEE_PAYMENT_TEXTS.changed,
      rows: deductions.filter((deduction) => !staysOnSalary(deduction)),
    },
    {
      title: CANCEL_EMPLOYEE_PAYMENT_TEXTS.keeps,
      text: CANCEL_EMPLOYEE_PAYMENT_TEXTS.kept,
      rows: deductions.filter(staysOnSalary),
    },
  ].filter(({ rows }) => rows.length > 0);
  return (
    <div className="flex flex-col gap-3 text-sm">
      {groups.map(({ title, text, rows }) => (
        <div key={title}>
          <p className="font-medium">{title}</p>
          <ul aria-label={title}>
            {rows.map((row) => (
              <li key={row.salary_id}>{text(row)}</li>
            ))}
          </ul>
        </div>
      ))}
    </div>
  );
}

export function CancelEmployeePaymentDialog({
  target,
  open,
  onOpenChange,
  onCanceled,
  onCloseAutoFocus,
}: {
  target: Target | null;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onCanceled: () => void;
  onCloseAutoFocus?: (event: Event) => void;
}) {
  const cancel = useCancelEmployeePayment();
  const description = useSettlementAdvice()(CANCEL_EMPLOYEE_PAYMENT_TEXTS.description);
  const isOwner = useIsOwner();
  const goesOn = target?.kind === "advance" && Boolean(target.advance_carry);
  const advance = useQuery({
    ...employeePaymentQueryOptions(target?.id ?? ""),
    enabled: open && goesOn,
    staleTime: 0,
  });
  const reading = goesOn && advance.isFetching && !cancel.isPending;
  let months: ReactNode = null;
  if (reading) {
    months = (
      <>
        <span className="sr-only">{CANCEL_EMPLOYEE_PAYMENT_TEXTS.monthsLoading}</span>
        <Skeleton className="h-12" />
      </>
    );
  } else if (advance.isError) {
    months = (
      <ErrorAlert message={CANCEL_EMPLOYEE_PAYMENT_TEXTS.monthsFailed} onRetry={() => void advance.refetch()} />
    );
  } else if (advance.data) {
    months = <AdvanceMonths deductions={advance.data.advance_carry?.deductions ?? []} />;
  }
  return (
    <ConfirmDialog
      open={open && target !== null}
      onOpenChange={onOpenChange}
      title={target ? cancelPaymentTitle(target) : ""}
      description={
        target?.kind === "advance" && !goesOn
          ? `${description} ${CANCEL_EMPLOYEE_PAYMENT_TEXTS.advance}`
          : description
      }
      notice={goesOn ? <div role={advance.isError ? undefined : "status"}>{months}</div> : undefined}
      confirmDisabled={reading || (goesOn && advance.isError)}
      confirmLabel={CANCEL_EMPLOYEE_PAYMENT_TEXTS.confirm}
      pendingLabel={CANCEL_EMPLOYEE_PAYMENT_TEXTS.pending}
      cancelLabel={CANCEL_EMPLOYEE_PAYMENT_TEXTS.dismiss}
      blockingCodes={{
        title_has_settlements: <SettledHint titleId={target?.title_id ?? null} />,
        [PERIOD_CLOSED]: (error) => {
          const month = isOwner ? errorMonth(error, PERIOD_CLOSED) : null;
          return month ? (
            <TextLink href={closeMonthPath(month)} className="mt-1 inline-block">
              {LOCK_TEXTS.goToClose}
            </TextLink>
          ) : null;
        },
      }}
      onConfirm={async () => {
        if (!target) return;
        try {
          await cancel.mutateAsync(target.id);
        } catch (error) {
          if (!isApiError(error) || error.code !== "invalid" || error.field !== "status") throw error;
          notify.info(CANCEL_EMPLOYEE_PAYMENT_TEXTS.already);
          onCanceled();
          return;
        }
        notify.success(CANCEL_EMPLOYEE_PAYMENT_TEXTS.done);
        onCanceled();
      }}
      onCloseAutoFocus={onCloseAutoFocus}
    />
  );
}
