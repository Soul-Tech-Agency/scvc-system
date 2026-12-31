"use client";

import { CheckCircle2, Clock, Lock, Minus, Scale, TriangleAlert } from "lucide-react";
import Link from "next/link";
import { parseAsString, useQueryState } from "nuqs";
import { useState } from "react";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { EmptyState } from "@/components/shared/empty-state";
import { ErrorAlert } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { Money } from "@/components/shared/formatted-values";
import { PageHeader } from "@/components/shared/page-header";
import { StatusBadge } from "@/components/shared/status-badge";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import { TableBody, TableCaption, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { useCan } from "@/lib/account/active-company-context";
import { isApiError } from "@/lib/api/api-error";
import { MINUS_SIGN, formatMoney } from "@/lib/formatters";
import { addMonths, currentMonthInBrasilia, isYearMonth } from "@/lib/month";
import { notify } from "@/lib/notify";
import { advanceMonthsText, type AdvancePart, type EmployeePayment } from "@/lib/records/employee-payments";

import {
  SALARY_CHANGED_CODE,
  UnsaidAdvancesError,
  useApplyNet,
  useMonthSalaries,
  useReconciliation,
} from "../api/reconciliation";
import { competenceDate, formatCompetence } from "../lib/competence";
import { employeePaymentPath, newRunPath } from "../lib/paths";
import { PAYROLL_CREATE, PAYROLL_READ } from "../lib/permissions";
import { advancesTakenFrom, launchedOf, paidOf, situationOf, sumOf, type ReconciliationRow, type Situation } from "../lib/reconciliation";
import { CompetenceSelect } from "./competence-select";
import { ScrollTable } from "./scroll-table";

export const RECONCILIATION_TEXTS = {
  title: "Conciliação",
  description: "O líquido da folha do contador ao lado do salário lançado em Contas a pagar. Os vales já estão descontados.",
  caption: (month: string) => `Conciliação do líquido com o salário de ${month}`,
  removedEmployee: "Funcionário removido",
  seePayment: "Ver o pagamento",
  seePaymentOf: (name: string) => `Ver o pagamento de ${name}`,
  apply: "Usar o líquido do contador",
  applyTo: (name: string) => `Usar o líquido do contador para ${name}`,
  confirmTitle: (name: string) => `Usar o líquido do contador para ${name}?`,
  confirmBody: (before: string, after: string) =>
    `A conta do salário passa de ${before} para ${after}. A diferença entra em Salários do mês como “Ajuste ao líquido do contador”. Nada é pago por aqui, e o vencimento continua o mesmo.`,
  applied: "Conta ajustada ao líquido do contador.",
  taken: (parts: readonly AdvancePart[]) => `Já descontado: ${formatMoney(sumOf(parts))} ${advanceMonthsText(parts)}`,
  givesBack: (difference: number, advances: number) =>
    difference < advances
      ? `O funcionário vai receber de volta ${formatMoney(difference)} do vale.`
      : `O funcionário vai receber de volta os ${formatMoney(advances)} do vale.`,
  unchecked: "Não foi possível conferir os vales.",
  uncheckedInWindow:
    "Não foi possível conferir os vales. Pode confirmar assim mesmo: o vale deste salário é conferido antes de salvar.",
  byHand: (canRedo: boolean) =>
    `Este salário foi registrado à mão: ${
      canRedo ? "cancele o pagamento e registre de novo" : "peça a quem pode cancelar o pagamento e registrar de novo"
    } com o valor certo.`,
  emptyTitle: (month: string) => `Nenhuma folha mensal em ${month}`,
  emptyBody: "Registre a folha do mês para comparar o líquido com o salário lançado.",
  recordRun: "Registrar folha",
  loadError: "Não foi possível carregar a conciliação.",
};

const SITUATIONS = {
  matches: { variant: "success", icon: CheckCircle2, label: "Confere" },
  differs: { variant: "warning", icon: TriangleAlert, label: "Diferença" },
  paid: { variant: "warning", icon: Lock, label: "Diferença, já com pagamento" },
  several: { variant: "warning", icon: TriangleAlert, label: "Diferença, mais de um salário" },
  not_launched: { variant: "outline", icon: Clock, label: "Sem salário lançado" },
  nothing_to_pay: { variant: "outline", icon: Minus, label: "Sem líquido a pagar" },
} as const satisfies Record<Situation, unknown>;

function nameOf(row: ReconciliationRow): string {
  return row.employee_purged || !row.employee_name ? RECONCILIATION_TEXTS.removedEmployee : row.employee_name;
}

function signed(cents: number): string {
  if (cents === 0) return formatMoney(0);
  return `${cents > 0 ? "+" : MINUS_SIGN}${formatMoney(Math.abs(cents))}`;
}

function ReconciliationTable({
  month,
  rows,
  salaries,
  onApply,
}: {
  month: string;
  rows: ReconciliationRow[];
  salaries: readonly EmployeePayment[];
  onApply: ((row: ReconciliationRow) => void) | null;
}) {
  const canSeePayments = useCan("employee_payment:read");
  return (
    <ScrollTable label={RECONCILIATION_TEXTS.caption(month)}>
      <TableCaption className="sr-only">{RECONCILIATION_TEXTS.caption(month)}</TableCaption>
      <TableHeader>
        <TableRow>
          <TableHead scope="col">Funcionário</TableHead>
          <TableHead scope="col" className="text-right">Líquido do contador</TableHead>
          <TableHead scope="col" className="text-right">Lançado</TableHead>
          <TableHead scope="col" className="text-right">Pago</TableHead>
          <TableHead scope="col" className="text-right">Diferença</TableHead>
          <TableHead scope="col">Situação</TableHead>
          <TableHead scope="col">
            <span className="sr-only">Ações</span>
          </TableHead>
        </TableRow>
      </TableHeader>
      <TableBody>
        {rows.map((row) => {
          const name = nameOf(row);
          const situation = situationOf(row);
          const advances = advancesTakenFrom(row, salaries);
          return (
            <TableRow key={`${row.employee_id}-${row.payroll_run_employee_id}`}>
              <TableHead scope="row">{name}</TableHead>
              <TableCell className="text-right">
                <Money value={row.net} />
              </TableCell>
              <TableCell className="text-right">
                <Money value={launchedOf(row)} />
              </TableCell>
              <TableCell className="text-right">
                <Money value={paidOf(row)} />
              </TableCell>
              <TableCell className="text-right tabular-nums">
                {signed(row.difference)}
                {advances.length > 0 ? (
                  <span className="block min-w-48 whitespace-normal text-muted-foreground">{RECONCILIATION_TEXTS.taken(advances)}</span>
                ) : null}
              </TableCell>
              <TableCell>
                <StatusBadge {...SITUATIONS[situation]} />
              </TableCell>
              <TableCell>
                <div className="flex flex-wrap items-center justify-end gap-2">
                  {canSeePayments
                    ? row.payments.map((payment) => (
                        <Link
                          key={payment.id}
                          href={employeePaymentPath(payment.id)}
                          aria-label={RECONCILIATION_TEXTS.seePaymentOf(name)}
                          className="underline underline-offset-4"
                        >
                          {RECONCILIATION_TEXTS.seePayment}
                        </Link>
                      ))
                    : null}
                  {onApply && situation === "differs" ? (
                    <Button
                      type="button"
                      variant="outline"
                      className="max-md:min-h-11"
                      aria-label={RECONCILIATION_TEXTS.applyTo(name)}
                      onClick={() => onApply(row)}
                    >
                      {RECONCILIATION_TEXTS.apply}
                    </Button>
                  ) : null}
                </div>
              </TableCell>
            </TableRow>
          );
        })}
      </TableBody>
    </ScrollTable>
  );
}

function ReconciliationContent() {
  const canCreateRun = useCan(PAYROLL_CREATE);
  const canReadPayments = useCan("employee_payment:read");
  const canCreatePayments = useCan("employee_payment:create");
  const canCancelPayments = useCan("employee_payment:delete");
  const canReadPartners = useCan("partner:read");
  const canReadCategories = useCan("category:read");
  const canRedo = canCancelPayments && canCreatePayments && canReadPartners && canReadCategories;
  const [param, setParam] = useQueryState("competencia", parseAsString);
  const month = isYearMonth(param) ? param : addMonths(currentMonthInBrasilia(), -1);
  const competence = competenceDate(month);
  const label = formatCompetence(competence);
  const reconciliation = useReconciliation(competence);
  const mayHaveAdvances = reconciliation.data?.some((row) => row.difference > 0 && row.payments.length > 0) ?? false;
  const salaries = useMonthSalaries(month, { enabled: canReadPayments && mayHaveAdvances });
  const apply = useApplyNet();
  const [applying, setApplying] = useState<{ row: ReconciliationRow; salary?: EmployeePayment } | null>(null);
  const known = applying?.salary ? [applying.salary] : (salaries.data ?? []);
  const advances = applying ? sumOf(advancesTakenFrom(applying.row, known)) : 0;
  const unchecked = applying !== null && !applying.salary && applying.row.difference > 0 && salaries.isLoadingError;

  if (isApiError(reconciliation.error) && reconciliation.error.status === 403) return <ForbiddenState />;

  return (
    <div className="flex flex-col gap-6">
      <PageHeader
        title={RECONCILIATION_TEXTS.title}
        description={RECONCILIATION_TEXTS.description}
        actions={<CompetenceSelect value={month} onChange={(next) => void setParam(next)} />}
      />
      {reconciliation.isPending ? (
        <div className="flex flex-col gap-3" aria-busy="true">
          {Array.from({ length: 3 }, (_, index) => (
            <Skeleton key={index} className="h-10 w-full" />
          ))}
        </div>
      ) : reconciliation.isError ? (
        <ErrorAlert message={RECONCILIATION_TEXTS.loadError} onRetry={() => void reconciliation.refetch()} />
      ) : reconciliation.data.length === 0 ? (
        <EmptyState
          icon={Scale}
          title={RECONCILIATION_TEXTS.emptyTitle(label)}
          description={RECONCILIATION_TEXTS.emptyBody}
          action={
            canCreateRun ? (
              <Button asChild>
                <Link href={newRunPath(month)}>{RECONCILIATION_TEXTS.recordRun}</Link>
              </Button>
            ) : undefined
          }
        />
      ) : (
        <>
          {salaries.isLoadingError ? (
            <ErrorAlert message={RECONCILIATION_TEXTS.unchecked} onRetry={() => void salaries.refetch()} />
          ) : null}
          <ReconciliationTable
            month={label}
            rows={reconciliation.data}
            salaries={salaries.data ?? []}
            onApply={canReadPayments && canCreatePayments ? (row) => setApplying({ row }) : null}
          />
        </>
      )}
      <ConfirmDialog
        open={applying !== null}
        onOpenChange={(open) => {
          if (!open) setApplying(null);
        }}
        title={RECONCILIATION_TEXTS.confirmTitle(applying ? nameOf(applying.row) : "")}
        description={
          applying
            ? RECONCILIATION_TEXTS.confirmBody(formatMoney(launchedOf(applying.row)), formatMoney(applying.row.net))
            : ""
        }
        notice={
          applying && advances > 0 ? (
            <Alert variant="warning" role="status">
              <TriangleAlert aria-hidden="true" />
              <AlertDescription>{RECONCILIATION_TEXTS.givesBack(applying.row.difference, advances)}</AlertDescription>
            </Alert>
          ) : unchecked ? (
            <ErrorAlert message={RECONCILIATION_TEXTS.uncheckedInWindow} onRetry={() => void salaries.refetch()} />
          ) : undefined
        }
        noticeDescribes
        confirmLabel={RECONCILIATION_TEXTS.apply}
        pendingLabel="Ajustando…"
        variant="default"
        codes={[SALARY_CHANGED_CODE, "conflict", "not_scheduled_salary", "title_has_settlements", "salary_deductions_exceed"]}
        codeHints={{ not_scheduled_salary: RECONCILIATION_TEXTS.byHand(canRedo) }}
        onError={(error) => {
          if (applying && error instanceof UnsaidAdvancesError) setApplying({ ...applying, salary: error.salary });
        }}
        onConfirm={async () => {
          if (!applying) return;
          await apply.mutateAsync({ row: applying.row, advances });
          notify.success(RECONCILIATION_TEXTS.applied);
        }}
      />
    </div>
  );
}

export function ReconciliationPage() {
  return useCan(PAYROLL_READ) ? <ReconciliationContent /> : <ForbiddenState />;
}
