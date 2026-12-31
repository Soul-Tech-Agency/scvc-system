"use client";

import { AlertCircle, CheckCircle2, CircleDashed, CircleSlash, Clock, Info, TriangleAlert, type LucideIcon } from "lucide-react";
import Link from "next/link";
import { useState } from "react";

import { ErrorAlert } from "@/components/shared/error-state";
import { DateTime, Money } from "@/components/shared/formatted-values";
import { StatusBadge, type StatusBadgeVariant } from "@/components/shared/status-badge";
import { TextLink } from "@/components/shared/text-link";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import { Table, TableBody, TableCaption, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { useCan } from "@/lib/account/active-company-context";
import { formatCalendarDate, formatMoney } from "@/lib/formatters";
import { currentMonthInBrasilia } from "@/lib/month";
import { todayInBrasilia } from "@/lib/period";
import type { EmployeePayment } from "@/lib/records/employee-payments";

import { pendingAmountOf } from "../api/salary-change";
import { useEmployeePayments, useSalaryLaunches } from "../api/salary";
import type { Employee } from "../api/employees";
import type { SalaryLaunch } from "../api/salary";
import { editEmployeeHref, nameOf, paymentsHref } from "../lib/labels";
import { useSalaryAccess } from "../lib/salary-access";
import { NEW_PAYMENT_PATH, pendingAmountSpoken, pendingAmountText, paymentsOfMonthHref, repeatingLinesHref } from "../lib/salary-change";
import { amountCanChange, dueRuleText, editedText, monthText, orderLaunches, overdueSummary, salariesWithAdvance, salaryIsSet, situationOf, workedDaysText, type LaunchSituation } from "../lib/salary";
import { canResume, isStoppedOnwards, stopText } from "../lib/salary-stops";
import { LaunchAmountDialog } from "./launch-amount-dialog";
import { ResumeSalaryDialog, StopSalaryDialog } from "./salary-stop-dialogs";

const PAY_BY_HAND_CODES = new Set(["another_salary_paid", "other_record_salary"]);

const BADGES: Record<LaunchSituation["kind"], { label: string; variant: StatusBadgeVariant; icon: LucideIcon }> = {
  pending: { label: "Lançando", variant: "info", icon: Clock },
  waiting: { label: "Aguardando", variant: "warning", icon: Clock },
  failed: { label: "Não lançado", variant: "destructive", icon: TriangleAlert },
  open: { label: "Em aberto", variant: "outline", icon: CircleDashed },
  overdue: { label: "Vencida", variant: "destructive", icon: AlertCircle },
  partial: { label: "Paga parcialmente", variant: "warning", icon: Clock },
  paid: { label: "Paga", variant: "success", icon: CheckCircle2 },
  awaiting_reopen: { label: "Aguardando reabrir o mês", variant: "warning", icon: Clock },
  canceled: { label: "Cancelada", variant: "secondary", icon: CircleSlash },
};

function Situation({ launch, today, partnerId }: { launch: SalaryLaunch; today: string; partnerId: string }) {
  const canRead = useCan("employee_payment:read");
  const canWrite = useCan("employee_payment:create");
  const situation = situationOf(launch, today);
  const badge = BADGES[situation.kind];
  return (
    <span className="flex flex-col items-start gap-1">
      <StatusBadge variant={badge.variant} icon={badge.icon} label={badge.label} />
      {situation.kind === "canceled" && situation.reason ? (
        <span className="text-sm wrap-anywhere text-muted-foreground">{situation.reason}</span>
      ) : null}
      {situation.kind === "failed" || situation.kind === "waiting" ? <span className="text-sm text-muted-foreground">{situation.message}</span> : null}
      {situation.kind === "failed" && launch.failure_code === "salary_deductions_exceed" && canRead && canWrite ? (
        <TextLink
          href={repeatingLinesHref(partnerId, launch.reference_month)}
          aria-label={`Ajustar os descontos de todo mês a partir de ${monthText(launch.reference_month)}`}
        >
          Ajustar os descontos
        </TextLink>
      ) : null}
      {situation.kind === "failed" && PAY_BY_HAND_CODES.has(launch.failure_code ?? "") && canWrite ? (
        <TextLink href={NEW_PAYMENT_PATH} aria-label={`Registrar pagamento à mão de ${monthText(launch.reference_month)}`}>
          Registrar pagamento
        </TextLink>
      ) : null}
    </span>
  );
}

function AmountToPay({ payment, paid }: { payment: EmployeePayment; paid: boolean }) {
  return (
    <span className="text-sm text-muted-foreground">
      {paid ? "Pago: " : "A pagar: "}
      <Money value={payment.amount} />
      {payment.salary_lines.length > 0 ? ", já com acréscimos, descontos e vales" : ", já sem o vale"}
    </span>
  );
}

function AmountCell({
  launch,
  today,
  payment,
  align = "end",
}: {
  launch: SalaryLaunch;
  today: string;
  payment: EmployeePayment | undefined;
  align?: "start" | "end";
}) {
  const pending = pendingAmountOf(launch);
  const situation = situationOf(launch, today).kind;
  const left = situation === "partial" ? (launch.open_amount ?? null) : null;
  const days = workedDaysText(launch);
  const edited = editedText(launch);
  if (pending === null && !payment && left === null && days === null && edited === null) return <Money value={launch.amount} />;
  return (
    <span className={align === "end" ? "flex flex-col items-end gap-0.5" : "flex flex-col items-start gap-0.5"}>
      {pending === null ? (
        <Money value={launch.amount} />
      ) : (
        <>
          <span className="sr-only">{pendingAmountSpoken(launch.amount, pending)}</span>
          <span aria-hidden="true">
            <Money value={launch.amount} />
          </span>
          <span aria-hidden="true" className="text-sm text-muted-foreground">
            {pendingAmountText(pending)}
          </span>
        </>
      )}
      {payment ? <AmountToPay payment={payment} paid={situation === "paid"} /> : null}
      {left === null ? null : (
        <span className="text-sm text-muted-foreground">
          {"Falta "}
          <Money value={left} />
        </span>
      )}
      {days ? <span className="text-sm text-muted-foreground">{`Proporcional: ${days}`}</span> : null}
      {edited ? <span className="text-sm text-muted-foreground">{edited}</span> : null}
    </span>
  );
}

function MonthPaymentsLink({ partnerId, launch, phone }: { partnerId: string; launch: SalaryLaunch; phone?: boolean }) {
  const label = monthText(launch.reference_month);
  const href = paymentsOfMonthHref(partnerId, launch.reference_month);
  if (phone) {
    return (
      <Button asChild variant="outline" className="w-full">
        <Link href={href} aria-label={`Ver pagamentos de ${label}`}>
          Ver pagamentos do mês
        </Link>
      </Button>
    );
  }
  return (
    <TextLink href={href} aria-label={`Ver pagamentos de ${label}`}>
      Ver pagamentos do mês
    </TextLink>
  );
}

function AccountLink({ launch, allowed }: { launch: SalaryLaunch; allowed: boolean }) {
  if (!allowed || !launch.title_id) return null;
  return (
    <TextLink
      href={`/financeiro/contas-a-pagar/${launch.title_id}`}
      aria-label={`Ver a conta do salário ${monthText(launch.reference_month)}`}
    >
      Ver a conta
    </TextLink>
  );
}

function EditAmountButton({
  launch,
  onEdit,
  phone,
}: {
  launch: SalaryLaunch;
  onEdit: (launch: SalaryLaunch) => void;
  phone?: boolean;
}) {
  return (
    <Button
      type="button"
      variant="outline"
      size={phone ? "default" : "sm"}
      className={phone ? "w-full" : undefined}
      aria-label={`Alterar o valor de ${monthText(launch.reference_month)}`}
      onClick={() => onEdit(launch)}
    >
      Alterar valor
    </Button>
  );
}

function dueOf(launch: SalaryLaunch): string {
  return launch.title_next_due_on ?? launch.due_on;
}

export function SalaryLaunchesSection({ employee, canEdit }: { employee: Employee; canEdit: boolean }) {
  const launches = useSalaryLaunches(employee.id, { enabled: true });
  const canSeeTitles = useCan("title:read");
  const canSeePayments = useCan("employee_payment:read");
  const { canSet } = useSalaryAccess();
  const [editing, setEditing] = useState<SalaryLaunch | null>(null);
  const [changing, setChanging] = useState<"stop" | "resume" | null>(null);
  const [today] = useState(() => todayInBrasilia());
  const [currentMonth] = useState(() => currentMonthInBrasilia());
  const rows = orderLaunches(launches.data?.data ?? []);
  const payments = useEmployeePayments(employee.partner_id, { enabled: canSeePayments && rows.length > 0 }).data;
  const withAdvance = salariesWithAdvance(payments?.data ?? []);
  const shownPaymentOf = (launch: SalaryLaunch) =>
    payments?.data.find(
      ({ id, gross_amount }) =>
        id === launch.employee_payment_id &&
        gross_amount !== null &&
        (withAdvance.has(id) || situationOf(launch, today).kind === "partial"),
    );
  const waitingAdvances = payments?.meta.totals.waiting_advances ?? 0;
  const terminated = employee.terminated_on !== null;
  const summary = overdueSummary(rows, today);
  const hasSalary = salaryIsSet(employee);
  const stops = launches.data?.stops ?? [];
  const canStop = canSet && hasSalary && !terminated && launches.data !== undefined;

  return (
    <div className="flex flex-col gap-3">
      <div className="flex flex-wrap items-center justify-between gap-2">
        {hasSalary && !terminated && employee.salary != null ? (
          <p>
            {"Salário mensal "}
            <Money value={employee.salary} />
            {` · ${dueRuleText(employee)}`}
          </p>
        ) : (
          <span />
        )}
        <div className="flex flex-wrap gap-2 max-sm:w-full max-sm:flex-col">
          {canStop && canResume(stops, currentMonth) ? (
            <Button type="button" variant="outline" onClick={() => setChanging("resume")}>
              Voltar a lançar
            </Button>
          ) : null}
          {canStop && !isStoppedOnwards(stops) ? (
            <Button type="button" variant="outline" onClick={() => setChanging("stop")}>
              Parar de lançar
            </Button>
          ) : null}
          <Button asChild variant="outline">
            <Link href={paymentsHref(employee.partner_id)}>Ver pagamentos</Link>
          </Button>
        </div>
      </div>
      {stops.length > 0 ? (
        <ul className="flex flex-col gap-1">
          {stops.map((stop) => (
            <li key={stop.first_month} className="wrap-anywhere">{stopText(stop)}</li>
          ))}
        </ul>
      ) : null}
      {employee.salary_informed_paid_month ? (
        <p className="text-sm text-muted-foreground">
          {`${monthText(employee.salary_informed_paid_month)}: informado como pago`}
        </p>
      ) : null}
      {summary ? (
        <Alert variant="destructive" role="status">
          <AlertCircle aria-hidden="true" />
          <AlertDescription>{summary}</AlertDescription>
        </Alert>
      ) : null}
      {waitingAdvances > 0 ? (
        <Alert variant="info" role="status">
          <Info aria-hidden="true" />
          <AlertDescription>{`Falta descontar ${formatMoney(waitingAdvances)} de vale`}</AlertDescription>
        </Alert>
      ) : null}
      {launches.isPending ? (
        <div role="status" aria-busy="true" className="flex flex-col gap-2">
          <span className="sr-only">Carregando…</span>
          <Skeleton className="h-10" />
          <Skeleton className="h-10" />
          <Skeleton className="h-10" />
        </div>
      ) : launches.error ? (
        <ErrorAlert message="Não foi possível carregar o salário lançado." onRetry={() => void launches.refetch()} />
      ) : rows.length === 0 ? (
        hasSalary && isStoppedOnwards(stops) ? (
          <p>Nenhum mês lançado: o salário está parado.</p>
        ) : hasSalary ? (
          <div className="flex flex-col items-start gap-2">
            <p>Os meses ainda serão lançados. Isso leva alguns instantes.</p>
            <Button type="button" variant="outline" onClick={() => void launches.refetch()}>
              Atualizar
            </Button>
          </div>
        ) : (
          <div className="flex flex-col items-start gap-2">
            <p>
              {canEdit
                ? "Nenhum salário lançado. Este funcionário ainda não tem salário. Informe o salário para lançar os meses."
                : "Nenhum salário lançado. Este funcionário ainda não tem salário."}
            </p>
            {canEdit ? (
              <Button asChild>
                <Link href={editEmployeeHref(employee.id)}>Informar o salário</Link>
              </Button>
            ) : null}
          </div>
        )
      ) : (
        <>
          <div className="max-md:hidden">
            <Table>
              <TableCaption className="sr-only">{`Salário lançado de ${nameOf(employee)}`}</TableCaption>
              <TableHeader>
                <TableRow>
                  <TableHead scope="col">Mês</TableHead>
                  <TableHead scope="col">Vencimento</TableHead>
                  <TableHead scope="col" className="text-right">
                    Valor
                  </TableHead>
                  <TableHead scope="col">Situação</TableHead>
                  <TableHead scope="col">Conta</TableHead>
                </TableRow>
              </TableHeader>
              <TableBody>
                {rows.map((launch) => (
                  <TableRow
                    key={launch.id}
                    className={situationOf(launch, today).kind === "canceled" ? "text-muted-foreground" : undefined}
                  >
                    <TableCell className="tabular-nums">{monthText(launch.reference_month)}</TableCell>
                    <TableCell className="tabular-nums">
                      <DateTime value={dueOf(launch)} format="date" />
                    </TableCell>
                    <TableCell className="text-right">
                      <AmountCell launch={launch} today={today} payment={shownPaymentOf(launch)} />
                    </TableCell>
                    <TableCell>
                      <Situation launch={launch} today={today} partnerId={employee.partner_id} />
                    </TableCell>
                    <TableCell>
                      {launch.cancel_reason === "replaced_by_manual" ? (
                        canSeePayments ? (
                          <MonthPaymentsLink partnerId={employee.partner_id} launch={launch} />
                        ) : null
                      ) : (
                        <span className="flex flex-wrap items-center gap-3">
                          <AccountLink launch={launch} allowed={canSeeTitles} />
                          {canSet && amountCanChange(launch) ? <EditAmountButton launch={launch} onEdit={setEditing} /> : null}
                        </span>
                      )}
                    </TableCell>
                  </TableRow>
                ))}
              </TableBody>
            </Table>
          </div>
          <ul className="flex flex-col gap-3 md:hidden" aria-label={`Salário lançado de ${nameOf(employee)}`}>
            {rows.map((launch) => (
              <li key={launch.id} className="flex flex-col gap-1 surface p-3">
                <div className="flex items-start justify-between gap-2">
                  <span className="font-medium tabular-nums">{monthText(launch.reference_month)}</span>
                  <Situation launch={launch} today={today} partnerId={employee.partner_id} />
                </div>
                <span className="text-sm text-muted-foreground">{`Vence em ${formatCalendarDate(dueOf(launch))}`}</span>
                <AmountCell launch={launch} today={today} payment={shownPaymentOf(launch)} align="start" />
                {launch.cancel_reason === "replaced_by_manual" ? (
                  canSeePayments ? (
                    <MonthPaymentsLink partnerId={employee.partner_id} launch={launch} phone />
                  ) : null
                ) : canSeeTitles && launch.title_id ? (
                  <Button asChild variant="outline" className="w-full">
                    <Link
                      href={`/financeiro/contas-a-pagar/${launch.title_id}`}
                      aria-label={`Ver a conta do salário ${monthText(launch.reference_month)}`}
                    >
                      Ver a conta
                    </Link>
                  </Button>
                ) : null}
                {canSet && amountCanChange(launch) ? <EditAmountButton launch={launch} onEdit={setEditing} phone /> : null}
              </li>
            ))}
          </ul>
        </>
      )}
      {changing === "stop" ? (
        <StopSalaryDialog
          employee={employee}
          launches={rows}
          hasOlderLaunches={(launches.data?.meta.total ?? 0) > rows.length}
          onClose={() => setChanging(null)}
        />
      ) : null}
      {changing === "resume" ? <ResumeSalaryDialog employee={employee} onClose={() => setChanging(null)} /> : null}
      {editing ? <LaunchAmountDialog employee={employee} launch={editing} onClose={() => setEditing(null)} /> : null}
      {terminated && employee.terminated_on ? (
        <p className="text-sm text-muted-foreground">
          {`Desligado em ${formatCalendarDate(employee.terminated_on)}: nenhum mês novo é lançado. Os meses seguintes ainda abertos foram cancelados.`}
        </p>
      ) : null}
    </div>
  );
}

