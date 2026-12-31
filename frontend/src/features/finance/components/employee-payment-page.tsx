"use client";

import { Ban, CircleCheck, TriangleAlert } from "lucide-react";
import { useRef, useState } from "react";

import { DocumentTitle } from "@/components/shared/document-title";
import { ErrorAlert } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { DateTime, Money } from "@/components/shared/formatted-values";
import { LabeledValue, LabeledValueList } from "@/components/shared/labeled-value";
import { NotFoundState } from "@/components/shared/not-found-state";
import { PageBreadcrumb } from "@/components/shared/page-breadcrumb";
import { PageHeader } from "@/components/shared/page-header";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import { useCan } from "@/lib/account/active-company-context";
import { errorMessage } from "@/lib/api/api-error";
import { formatCalendarDate, formatMoney } from "@/lib/formatters";
import { formatYearMonth } from "@/lib/month";
import { todayInBrasilia } from "@/lib/period";

import { useEmployeePayment, type EmployeePayment } from "../api/employee-payments";
import {
  daysText,
  employeePaymentKindLabel,
  halfDaysOf,
  perDayAmount,
} from "../lib/employee-payments";
import { REMOVED_CATEGORY_LABEL } from "../lib/labels";
import { isForbidden, isNotFound } from "../lib/page-errors";
import { OPERATION_PATHS, titleHref } from "../lib/paths";
import { useSettlementAdvice } from "../lib/settlement-advice";
import { useCanAll } from "../lib/use-can-all";
import { CancelEmployeePaymentDialog } from "./cancel-employee-payment-dialog";
import { BlocksSkeleton, TitleSkeleton } from "./detail-parts";
import { employeeLink, isPaymentOverdue, paymentDueOn } from "./employee-payments-page";
import { EmployeePaymentStatusBadge, TitleBadges } from "./finance-badges";
import { RowActions, type RowAction } from "./row-actions";
import {
  AdvanceCarryNotice,
  AdvanceExcess,
  AdvanceTaken,
  SALARY_ADVANCE_TEXTS,
  SalaryLines,
  UndeductedAdvances,
} from "./salary-advances";
import { StatusBlock } from "./status-block";
import { TextLink } from "@/components/shared/text-link";

export const EMPLOYEE_PAYMENT_TEXTS = {
  list: "Pagamentos a funcionários",
  listLower: "pagamentos a funcionários",
  title: "Pagamento a funcionário",
  removedTitle: "Pagamento a uma pessoa removida",
  removedPerson: "Pessoa removida",
  more: "Mais ações",
  registered: "Registrado",
  canceled: "Cancelado",
  canceledText: "Este pagamento foi cancelado e não gera conta a pagar.",
  seeTitle: "Ver a conta a pagar",
  about: "O pagamento",
  title_section: "A conta a pagar",
  fix: "Como corrigir",
  fixRegistered: (canRedo: boolean) =>
    `Se o valor, o tipo ou o mês estiverem errados, ${
      canRedo ? "cancele o pagamento e registre de novo" : "peça a quem pode cancelar e registrar de novo"
    }. Só o vencimento pode ser mudado direto na conta a pagar.`,
  fixSettled:
    "A conta a pagar tem baixa. Se o mês estiver fechado, o dono precisa reabrir antes. Depois, estorne a baixa e cancele o pagamento.",
  fixCanceled: "Nada a corrigir: este pagamento não vale.",
  cancel: "Cancelar pagamento",
};

export function paymentHeading(payment: Pick<EmployeePayment, "employee_name">): string {
  return payment.employee_name === null ? EMPLOYEE_PAYMENT_TEXTS.removedTitle : `Pagamento a ${payment.employee_name}`;
}

export function paymentDescription(payment: Pick<EmployeePayment, "kind" | "reference_month" | "days">): string {
  if (payment.kind === "daily_wage" && payment.days !== null) {
    return `Diárias · ${formatYearMonth(payment.reference_month)} (${daysText(payment.days)})`;
  }
  return `${employeePaymentKindLabel(payment.kind)} · ${formatYearMonth(payment.reference_month)}`;
}

export function registeredPaymentSentence(payment: EmployeePayment, today: string): string {
  const amount = formatMoney(payment.amount);
  const name = payment.employee_name ?? EMPLOYEE_PAYMENT_TEXTS.removedPerson;
  if (payment.title_status === "settled") return `${amount} pago a ${name}.`;
  const due = formatCalendarDate(paymentDueOn(payment));
  return isPaymentOverdue(payment, today)
    ? `${amount} a pagar a ${name}, venceu em ${due}.`
    : `${amount} a pagar a ${name}, vence em ${due}.`;
}

function EmployeeValue({ payment }: { payment: EmployeePayment }) {
  const canRead = useCan("employee:read");
  if (payment.employee_name === null) {
    return <span className="text-muted-foreground">{EMPLOYEE_PAYMENT_TEXTS.removedPerson}</span>;
  }
  if (!canRead) return <>{payment.employee_name}</>;
  return <TextLink href={employeeLink(payment.employee_id)}>{payment.employee_name}</TextLink>;
}

function PaymentView({ payment, onCanceled }: { payment: EmployeePayment; onCanceled: () => void }) {
  const canSeeTitles = useCan("title:read");
  const canSeeEmployees = useCan("employee:read");
  const canCancel = useCan("employee_payment:delete");
  const canRedo = useCanAll("employee_payment:delete", "employee_payment:create", "partner:read", "category:read");
  const advice = useSettlementAdvice();
  const [today] = useState(() => todayInBrasilia());
  const statusHeading = useRef<HTMLHeadingElement>(null);
  const canceled = useRef(false);
  const [confirming, setConfirming] = useState(false);
  const registered = payment.status === "registered";
  const titleLink = canSeeTitles && registered && payment.title_id ? titleHref(payment.title_id, "payable") : null;
  const heading = paymentHeading(payment);
  const isDaily = payment.kind === "daily_wage" && payment.days !== null;
  const perDay = isDaily && payment.days !== null ? perDayAmount(payment.amount, halfDaysOf(payment.days)) : null;
  const overdue = isPaymentOverdue(payment, today);

  const menu: RowAction[] = [
    ...(titleLink ? [{ kind: "link" as const, label: "Ver conta a pagar", href: titleLink }] : []),
    ...(canSeeEmployees
      ? [{ kind: "link" as const, label: "Ver funcionário", href: employeeLink(payment.employee_id) }]
      : []),
    ...(canCancel && registered
      ? [{ kind: "destructive" as const, label: EMPLOYEE_PAYMENT_TEXTS.cancel, onSelect: () => setConfirming(true) }]
      : []),
  ];

  return (
    <div className="mx-auto flex w-full max-w-3xl flex-col gap-8">
      <DocumentTitle title={heading} />
      <PageHeader
        className="pb-0"
        title={heading}
        badges={<EmployeePaymentStatusBadge status={payment.status} />}
        description={paymentDescription(payment)}
        breadcrumb={
          <PageBreadcrumb
            trail={[{ label: EMPLOYEE_PAYMENT_TEXTS.list, href: OPERATION_PATHS.employeePayments }]}
            current={`${employeePaymentKindLabel(payment.kind)} ${formatYearMonth(payment.reference_month)}`}
          />
        }
        actions={<RowActions label={EMPLOYEE_PAYMENT_TEXTS.more} actions={menu} visibleLabel />}
      />
      {registered ? (
        <StatusBlock
          variant={overdue ? "warning" : "success"}
          icon={overdue ? TriangleAlert : CircleCheck}
          title={EMPLOYEE_PAYMENT_TEXTS.registered}
          headingRef={statusHeading}
        >
          <p>{registeredPaymentSentence(payment, today)}</p>
          {titleLink ? <TextLink href={titleLink}>{EMPLOYEE_PAYMENT_TEXTS.seeTitle}</TextLink> : null}
        </StatusBlock>
      ) : (
        <StatusBlock variant="default" icon={Ban} title={EMPLOYEE_PAYMENT_TEXTS.canceled} headingRef={statusHeading}>
          <p>{EMPLOYEE_PAYMENT_TEXTS.canceledText}</p>
        </StatusBlock>
      )}
      <UndeductedAdvances payment={payment} />
      {payment.advance_carry ? (
        <AdvanceCarryNotice carry={payment.advance_carry} status={payment.status} />
      ) : (
        <AdvanceExcess payment={payment} />
      )}
      <section aria-labelledby="o-pagamento" className="flex flex-col gap-3">
        <h2 id="o-pagamento" className="text-lg font-semibold">
          {EMPLOYEE_PAYMENT_TEXTS.about}
        </h2>
        <LabeledValueList>
          <LabeledValue label="Funcionário" value={<EmployeeValue payment={payment} />} />
          <LabeledValue label="Tipo" value={employeePaymentKindLabel(payment.kind)} />
          {isDaily && payment.days !== null ? (
            <>
              <LabeledValue label="Dias pagos" value={daysText(payment.days)} />
              <LabeledValue label="Valor de um dia" value={<Money value={perDay} />} />
            </>
          ) : null}
          <LabeledValue label="Mês de referência" value={formatYearMonth(payment.reference_month)} />
          <SalaryLines payment={payment} />
          <LabeledValue label="Valor" value={<Money value={payment.amount} />} />
          {payment.advance_carry ? (
            <AdvanceTaken carry={payment.advance_carry} />
          ) : payment.deducted_amount !== null ? (
            <LabeledValue label={SALARY_ADVANCE_TEXTS.taken} value={<Money value={payment.deducted_amount} />} />
          ) : null}
          <LabeledValue label="Categoria" value={payment.category_name ?? REMOVED_CATEGORY_LABEL} />
          <LabeledValue label="Observações" value={payment.notes} />
          <LabeledValue label="Registrado em" value={<DateTime value={payment.created_at} format="date" />} />
        </LabeledValueList>
      </section>
      {registered && payment.title_status ? (
        <section aria-labelledby="a-conta" className="flex flex-col gap-3">
          <h2 id="a-conta" className="text-lg font-semibold">
            {EMPLOYEE_PAYMENT_TEXTS.title_section}
          </h2>
          <LabeledValueList>
            <LabeledValue
              label="Situação"
              value={<TitleBadges status={payment.title_status} overdue={overdue} kind="payable" />}
            />
            <LabeledValue label="Em aberto" value={<Money value={payment.open_amount} />} />
            <LabeledValue label="Vencimento" value={<DateTime value={paymentDueOn(payment)} format="date" />} />
          </LabeledValueList>
          {titleLink ? (
            <TextLink href={titleLink} className="self-start">
              {EMPLOYEE_PAYMENT_TEXTS.seeTitle}
            </TextLink>
          ) : null}
        </section>
      ) : null}
      <section aria-labelledby="como-corrigir" className="flex flex-col gap-3">
        <h2 id="como-corrigir" className="text-lg font-semibold">
          {EMPLOYEE_PAYMENT_TEXTS.fix}
        </h2>
        {registered ? (
          <>
            <p className="max-w-prose text-sm">{EMPLOYEE_PAYMENT_TEXTS.fixRegistered(canRedo)}</p>
            {payment.title_has_settlements ? (
              <Alert variant="warning" role="status">
                <TriangleAlert aria-hidden="true" />
                <AlertDescription>{advice(EMPLOYEE_PAYMENT_TEXTS.fixSettled)}</AlertDescription>
              </Alert>
            ) : null}
            {canCancel ? (
              <div>
                <Button
                  type="button"
                  variant="outline"
                  className="border-destructive text-destructive hover:text-destructive max-sm:w-full"
                  onClick={() => setConfirming(true)}
                >
                  {EMPLOYEE_PAYMENT_TEXTS.cancel}
                </Button>
              </div>
            ) : null}
          </>
        ) : (
          <p className="text-sm">{EMPLOYEE_PAYMENT_TEXTS.fixCanceled}</p>
        )}
      </section>
      <CancelEmployeePaymentDialog
        target={payment}
        open={confirming}
        onOpenChange={setConfirming}
        onCanceled={() => {
          canceled.current = true;
          onCanceled();
        }}
        onCloseAutoFocus={(event) => {
          if (!canceled.current) return;
          canceled.current = false;
          event.preventDefault();
          statusHeading.current?.focus();
        }}
      />
    </div>
  );
}

function EmployeePaymentLoader({ id }: { id: string }) {
  const payment = useEmployeePayment(id);
  const breadcrumb = (
    <PageBreadcrumb
      trail={[{ label: EMPLOYEE_PAYMENT_TEXTS.list, href: OPERATION_PATHS.employeePayments }]}
      current={EMPLOYEE_PAYMENT_TEXTS.title}
    />
  );

  if (payment.isPending) {
    return (
      <div className="mx-auto w-full max-w-3xl">
        <div className="pb-3">{breadcrumb}</div>
        <TitleSkeleton />
        <Skeleton className="mb-8 h-24" />
        <BlocksSkeleton blocks={4} />
      </div>
    );
  }
  if (isForbidden(payment.error)) return <ForbiddenState />;
  if (isNotFound(payment.error)) {
    return <NotFoundState listName={EMPLOYEE_PAYMENT_TEXTS.listLower} listHref={OPERATION_PATHS.employeePayments} />;
  }
  if (!payment.data) {
    return (
      <div className="mx-auto w-full max-w-3xl">
        <PageHeader title={EMPLOYEE_PAYMENT_TEXTS.title} breadcrumb={breadcrumb} />
        <ErrorAlert message={errorMessage(payment.error)} onRetry={() => void payment.refetch()} />
      </div>
    );
  }
  return <PaymentView payment={payment.data} onCanceled={() => void payment.refetch()} />;
}

export function EmployeePaymentPage({ id }: { id: string }) {
  const canRead = useCan("employee_payment:read");
  return canRead ? <EmployeePaymentLoader id={id} /> : <ForbiddenState />;
}
