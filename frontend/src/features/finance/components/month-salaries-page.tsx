"use client";

import { WalletCards } from "lucide-react";
import { parseAsString, useQueryStates } from "nuqs";
import { useId, useState, type ReactNode } from "react";

import { EmptyState } from "@/components/shared/empty-state";
import { ErrorAlert } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { Money } from "@/components/shared/formatted-values";
import { LoadingState } from "@/components/shared/loading-state";
import { MonthInput } from "@/components/shared/month-input";
import { PageHeader } from "@/components/shared/page-header";
import { TextLink } from "@/components/shared/text-link";
import { Button } from "@/components/ui/button";
import { Label } from "@/components/ui/label";
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { useCan } from "@/lib/account/active-company-context";
import { errorMessage } from "@/lib/api/api-error";
import { formatMoney } from "@/lib/formatters";
import { currentMonthInBrasilia, formatYearMonth, isYearMonth } from "@/lib/month";
import { usePartnerChipName } from "@/lib/record-chip-names";
import { advanceMonthsText } from "@/lib/records/employee-payments";

import { useMonthSalaries, type EmployeePayment } from "../api/employee-payments";
import { REMOVED_EMPLOYEE_LABEL, needsSeveralSalaries } from "../lib/employee-payments";
import { isForbidden } from "../lib/page-errors";
import { employeePaymentPath } from "../lib/paths";
import { advanceOrigins, salaryParts } from "../lib/salary-lines";
import { EmployeePaymentsNav } from "./employee-payments-nav";
import { RepeatingLinesDialog } from "./repeating-lines-dialog";
import { SalaryLinesDialog } from "./salary-lines-dialog";

export const MONTH_SALARIES_TEXTS = {
  title: "Salários do mês",
  description: "O que soma e o que desconta no salário de cada funcionário, e quanto falta pagar por ele.",
  month: "Mês do salário",
  caption: (month: string) => `Salários de ${formatYearMonth(month)}`,
  edit: (name: string) => `Acréscimos e descontos de ${name}`,
  repeat: "Todo mês",
  repeatOf: (name: string) => `Todo mês: acréscimos e descontos de ${name}`,
  paid: "Já tem pagamento: não muda",
  partlyPaid: (paid: number, left: number) => `Pago ${formatMoney(paid)}, falta ${formatMoney(left)}`,
  advancesWaiting: (waiting: number, taken: number) =>
    `Faltam ${formatMoney(waiting)}, ${needsSeveralSalaries(waiting, [taken]) ? "nos próximos salários" : "no próximo salário"}`,
  manual: "Registrado à mão",
  emptyTitle: "Nenhum salário neste mês",
  emptyText: "Escolha outro mês. O salário aparece aqui depois de lançado.",
};

const VALUE_HEADERS = ["Bruto", "Acréscimos", "Descontos", "Vales", "A pagar"];

function SalaryRow({
  payment,
  canWrite,
  onEdit,
  onRepeat,
}: {
  payment: EmployeePayment;
  canWrite: boolean;
  onEdit: () => void;
  onRepeat: () => void;
}) {
  const name = payment.employee_name ?? REMOVED_EMPLOYEE_LABEL;
  const parts = salaryParts(payment);
  const manual = payment.origin !== "scheduled_salary";
  const left = payment.open_amount ?? 0;
  const paid = payment.amount - left;
  const partlyPaid = paid > 0 && left > 0;
  const origins = advanceOrigins(payment);
  const advancesWaiting = payment.advances_waiting ?? 0;
  let action: ReactNode = null;
  if (manual) action = MONTH_SALARIES_TEXTS.manual;
  else if (payment.title_has_settlements) action = partlyPaid ? null : MONTH_SALARIES_TEXTS.paid;
  else if (canWrite) {
    action = (
      <Button type="button" variant="outline" className="max-md:h-11" aria-label={MONTH_SALARIES_TEXTS.edit(name)} onClick={onEdit}>
        Editar
      </Button>
    );
  }
  return (
    <TableRow>
      <TableHead scope="row" className="px-3 font-normal whitespace-normal">
        <TextLink href={employeePaymentPath(payment.id)}>{name}</TextLink>
      </TableHead>
      {[parts.gross, parts.added, -parts.deducted, -parts.advances].map((value, index) => (
        <TableCell key={VALUE_HEADERS[index]} className="px-3 text-right tabular-nums">
          <Money value={value === 0 ? 0 : value} />
          {VALUE_HEADERS[index] === "Vales" && origins.length > 0 ? (
            <span className="block text-sm text-muted-foreground">{advanceMonthsText(origins)}</span>
          ) : null}
          {VALUE_HEADERS[index] === "Vales" && advancesWaiting > 0 ? (
            <span className="block text-sm text-muted-foreground">
              {MONTH_SALARIES_TEXTS.advancesWaiting(advancesWaiting, parts.advances)}
            </span>
          ) : null}
        </TableCell>
      ))}
      <TableCell className="px-3 text-right font-semibold tabular-nums">
        <Money value={parts.net} />
        {partlyPaid ? (
          <span className="block text-sm font-normal text-muted-foreground">
            {MONTH_SALARIES_TEXTS.partlyPaid(paid, left)}
          </span>
        ) : null}
      </TableCell>
      <TableCell className="px-3 text-sm text-muted-foreground">
        <div className="flex flex-wrap items-center gap-2">
          {action}
          {canWrite ? (
            <Button
              type="button"
              variant="ghost"
              className="max-md:h-11"
              aria-label={MONTH_SALARIES_TEXTS.repeatOf(name)}
              onClick={onRepeat}
            >
              {MONTH_SALARIES_TEXTS.repeat}
            </Button>
          ) : null}
        </div>
      </TableCell>
    </TableRow>
  );
}

function MonthSalaries() {
  const monthId = useId();
  const canWrite = useCan("employee_payment:create");
  const [link, setLink] = useQueryStates({ mes: parseAsString, todo_mes: parseAsString });
  const linkedName = usePartnerChipName(link.todo_mes);
  const [month, setMonth] = useState(() => (isYearMonth(link.mes) ? link.mes : currentMonthInBrasilia()));
  const [editingId, setEditingId] = useState<string | null>(null);
  const [chosen, setChosen] = useState<Pick<EmployeePayment, "employee_id" | "employee_name"> | null>(null);
  const linked = canWrite && link.todo_mes ? { employee_id: link.todo_mes, employee_name: linkedName ?? "Funcionário" } : null;
  const repeating = chosen ?? linked;
  const valid = isYearMonth(month) ? month : null;
  const salaries = useMonthSalaries(valid);
  const editing = salaries.data?.find((payment) => payment.id === editingId);

  if (isForbidden(salaries.error)) return <ForbiddenState />;

  let content: ReactNode = null;
  if (valid !== null) {
    if (salaries.data === undefined) {
      content = salaries.isPending ? (
        <LoadingState rows={4} mobileRows={4} />
      ) : (
        <ErrorAlert message={errorMessage(salaries.error)} onRetry={() => void salaries.refetch()} />
      );
    } else if (salaries.data.length === 0) {
      content = (
        <div className="surface">
          <EmptyState icon={WalletCards} title={MONTH_SALARIES_TEXTS.emptyTitle} description={MONTH_SALARIES_TEXTS.emptyText} />
        </div>
      );
    } else {
      content = (
        <div className="surface">
          <Table>
            <caption className="sr-only">{MONTH_SALARIES_TEXTS.caption(valid)}</caption>
            <TableHeader>
              <TableRow className="hover:bg-transparent">
                <TableHead scope="col" className="bg-muted px-3">
                  Funcionário
                </TableHead>
                {VALUE_HEADERS.map((header) => (
                  <TableHead key={header} scope="col" className="bg-muted px-3 text-right">
                    {header}
                  </TableHead>
                ))}
                <TableHead scope="col" className="bg-muted px-3">
                  <span className="sr-only">Ações</span>
                </TableHead>
              </TableRow>
            </TableHeader>
            <TableBody>
              {[...salaries.data]
                .sort((a, b) => (a.employee_name ?? "").localeCompare(b.employee_name ?? "", "pt-BR"))
                .map((payment) => (
                  <SalaryRow
                    key={payment.id}
                    payment={payment}
                    canWrite={canWrite}
                    onEdit={() => setEditingId(payment.id)}
                    onRepeat={() => setChosen(payment)}
                  />
                ))}
            </TableBody>
          </Table>
        </div>
      );
    }
  }

  return (
    <div className="flex flex-col">
      <PageHeader title={MONTH_SALARIES_TEXTS.title} description={MONTH_SALARIES_TEXTS.description} />
      <EmployeePaymentsNav />
      <div className="mb-6 flex max-w-60 flex-col gap-2">
        <Label htmlFor={monthId}>{MONTH_SALARIES_TEXTS.month}</Label>
        <MonthInput id={monthId} value={month} onChange={setMonth} className="max-md:h-11" />
      </div>
      {content}
      {repeating && valid ? (
        <RepeatingLinesDialog
          key={repeating.employee_id}
          employee={repeating}
          month={valid}
          onClose={() => {
            setChosen(null);
            void setLink({ mes: null, todo_mes: null });
          }}
        />
      ) : null}
      {editing ? <SalaryLinesDialog payment={editing} onClose={() => setEditingId(null)} /> : null}
    </div>
  );
}

export function MonthSalariesPage() {
  const canRead = useCan("employee_payment:read");
  return canRead ? <MonthSalaries /> : <ForbiddenState />;
}
