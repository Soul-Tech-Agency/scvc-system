"use client";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { useCan } from "@/lib/account/active-company-context";
import { isApiError } from "@/lib/api/api-error";
import { formatYearMonth } from "@/lib/month";
import { notify } from "@/lib/notify";

import { useCancelEmployeePayment, type EmployeePayment } from "../api/employee-payments";
import { REMOVED_EMPLOYEE_LABEL, employeePaymentKindLabel } from "../lib/employee-payments";
import { titleHref } from "../lib/paths";
import { useSettlementAdvice } from "../lib/settlement-advice";
import { TextLink } from "@/components/shared/text-link";

export const CANCEL_EMPLOYEE_PAYMENT_TEXTS = {
  description:
    "O pagamento fica como Cancelado e a conta a pagar dele é removida. Se a conta já tem baixa, estorne a baixa antes.",
  advance:
    "Se este vale foi descontado do salário do mês, o valor volta para o salário. Se o salário já tem pagamento, ele não muda.",
  confirm: "Cancelar pagamento",
  pending: "Cancelando…",
  dismiss: "Voltar",
  done: "Pagamento cancelado.",
  already: "Esse pagamento já tinha sido cancelado.",
  seeTitle: "Ver a conta a pagar",
};

type Target = Pick<EmployeePayment, "id" | "kind" | "employee_name" | "reference_month" | "title_id">;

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
  return (
    <ConfirmDialog
      open={open && target !== null}
      onOpenChange={onOpenChange}
      title={target ? cancelPaymentTitle(target) : ""}
      description={
        target?.kind === "advance"
          ? `${description} ${CANCEL_EMPLOYEE_PAYMENT_TEXTS.advance}`
          : description
      }
      confirmLabel={CANCEL_EMPLOYEE_PAYMENT_TEXTS.confirm}
      pendingLabel={CANCEL_EMPLOYEE_PAYMENT_TEXTS.pending}
      cancelLabel={CANCEL_EMPLOYEE_PAYMENT_TEXTS.dismiss}
      blockingCodes={{ title_has_settlements: <SettledHint titleId={target?.title_id ?? null} /> }}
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
