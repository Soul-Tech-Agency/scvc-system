"use client";

import { WalletCards } from "lucide-react";
import { parseAsString, parseAsStringLiteral } from "nuqs";
import { useRef, useState, type ReactNode } from "react";

import { DataTable, createDataTableColumnHelper } from "@/components/shared/data-table";
import { EmptyState } from "@/components/shared/empty-state";
import { FilterBar } from "@/components/shared/filter-bar";
import { FilterSelect } from "@/components/shared/filter-select";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { DateTime, Money } from "@/components/shared/formatted-values";
import { MonthRangeFilter } from "@/components/shared/month-range-filter";
import { PageHeader } from "@/components/shared/page-header";
import { PartnerCombobox } from "@/components/shared/partner-combobox";
import { FilterField } from "@/components/shared/filter-field";
import { openPeriodControl } from "../lib/open-period";
import { Button } from "@/components/ui/button";
import { useCan } from "@/lib/account/active-company-context";
import { focusPageHeading } from "@/lib/focus-page-heading";
import { formatMoney } from "@/lib/formatters";
import { useListFilters, usePaginationParams } from "@/lib/list-params";
import { currentMonthInBrasilia, formatYearMonth } from "@/lib/month";
import { monthPeriodLabel, useMonthPeriodParams, type MonthPeriodValue } from "@/lib/month-period";
import { todayInBrasilia } from "@/lib/period";
import { cn } from "@/lib/utils";

import { useEmployeePayments, type EmployeePayment } from "../api/employee-payments";
import type { EmployeePaymentListParams } from "../api/keys";
import {
  EMPLOYEE_PAYMENT_KINDS,
  EMPLOYEE_PAYMENT_KIND_LABELS,
  REMOVED_EMPLOYEE_LABEL,
  employeePaymentCountText,
  employeePaymentKindLabel,
  halfDaysOf,
  paymentKindLine,
  perDayAmount,
  type EmployeePaymentKind,
} from "../lib/employee-payments";
import { usePartnerChipName } from "../lib/filter-names";
import { phoneChips } from "../lib/phone-chips";
import { isForbidden } from "../lib/page-errors";
import { OPERATION_PATHS, employeePaymentPath, titleHref } from "../lib/paths";
import { usePoliteText } from "../lib/use-polite-text";
import { CancelEmployeePaymentDialog } from "./cancel-employee-payment-dialog";
import { EmployeePaymentsNav } from "./employee-payments-nav";
import { EmployeePaymentStatusBadge, TitleBadges } from "./finance-badges";
import { CreateLink, FilteredEmpty, ListCount } from "@/components/shared/list-parts";
import { RowActions, type RowAction } from "./row-actions";
import { TextLink } from "@/components/shared/text-link";

export const DEFAULT_PAYMENT_MONTHS = "3m";

export const EMPLOYEE_PAYMENTS_TEXTS = {
  title: "Pagamentos a funcionários",
  description: "O que a companhia pagou a cada funcionário, por tipo e mês. Cada pagamento gera uma conta a pagar.",
  create: "Registrar pagamento",
  caption: "Lista de pagamentos a funcionários",
  emptyTitle: "Nenhum pagamento neste período",
  emptyText:
    "Registre aqui o salário, as diárias, o vale, as horas extras e o que mais a companhia paga a cada funcionário. Cada pagamento gera uma conta a pagar.",
  filteredText:
    "Nenhum pagamento corresponde aos filtros escolhidos. Confira o que você escolheu ou limpe os filtros.",
  changePeriod: "Mudar o período",
};

const ORIGIN_VALUES = ["manual", "scheduled_salary"] as const;
const ORIGIN_OPTIONS = [
  { value: "scheduled_salary", label: "Lançado automaticamente" },
  { value: "manual", label: "Manual" },
] as const;
export const AUTO_LAUNCH_TEXT = "Lançado automaticamente";

const STATUS_VALUES = ["canceled", "todas"] as const;
type StatusFilter = (typeof STATUS_VALUES)[number];

const STATUS_OPTIONS = [
  { value: "registered", label: "Registrados" },
  { value: "canceled", label: "Cancelados" },
] as const;

const KIND_OPTIONS = EMPLOYEE_PAYMENT_KINDS.map((kind) => ({ value: kind, label: EMPLOYEE_PAYMENT_KIND_LABELS[kind] }));

const paymentFilters = {
  funcionario: parseAsString,
  tipo: parseAsStringLiteral(EMPLOYEE_PAYMENT_KINDS),
  situacao: parseAsStringLiteral(STATUS_VALUES),
  origem: parseAsStringLiteral(ORIGIN_VALUES),
};

type FilterValues = {
  months: MonthPeriodValue;
  funcionario: string | null;
  tipo: EmployeePaymentKind | null;
  situacao: StatusFilter | null;
  origem: (typeof ORIGIN_VALUES)[number] | null;
};

export function totalLineText(amount: number, count: number | null): string {
  const tail =
    count === null
      ? "nos pagamentos registrados"
      : count === 1
        ? "no único pagamento registrado"
        : `nos ${count} pagamentos registrados`;
  return `Total no filtro: ${formatMoney(amount)} (${tail})`;
}

export function isPaymentOverdue(payment: EmployeePayment, today: string): boolean {
  if (payment.status !== "registered" || payment.title_status === "settled") return false;
  if (payment.title_overdue !== null) return payment.title_overdue;
  return (payment.open_amount ?? 0) > 0 && payment.due_on < today;
}

export function paymentDueOn(payment: EmployeePayment): string {
  return payment.title_next_due_on ?? payment.due_on;
}

function employeeName(payment: EmployeePayment): string {
  return payment.employee_name ?? REMOVED_EMPLOYEE_LABEL;
}

export function employeeLink(employeeId: string): string {
  return `/funcionarios?parceiro=${employeeId}&situacao=all`;
}

export function PaymentSituation({ payment, today }: { payment: EmployeePayment; today: string }) {
  if (payment.status === "canceled") return <EmployeePaymentStatusBadge status="canceled" />;
  if (!payment.title_status) return null;
  return (
    <span className="flex flex-col gap-1">
      <TitleBadges status={payment.title_status} overdue={isPaymentOverdue(payment, today)} kind="payable" />
      {payment.title_status !== "settled" ? (
        <span className="text-sm text-muted-foreground">
          {"vence em "}
          <DateTime value={paymentDueOn(payment)} format="date" />
        </span>
      ) : null}
    </span>
  );
}

function PaymentValue({ payment }: { payment: EmployeePayment }) {
  const perDay =
    payment.kind === "daily_wage" && payment.days !== null
      ? perDayAmount(payment.amount, halfDaysOf(payment.days))
      : null;
  return (
    <span className="flex flex-col items-end">
      <Money value={payment.amount} />
      {perDay !== null ? (
        <span className="text-sm text-muted-foreground">
          <Money value={perDay} per="dia" />
        </span>
      ) : null}
    </span>
  );
}

export function useEmployeePaymentActions() {
  const canSeeTitles = useCan("title:read");
  const canSeeEmployees = useCan("employee:read");
  const canCancel = useCan("employee_payment:delete");
  return (payment: EmployeePayment, cancel: () => void): RowAction[] => {
    const registered = payment.status === "registered";
    return [
      { kind: "link", label: "Ver pagamento", href: employeePaymentPath(payment.id) },
      ...(canSeeTitles && registered && payment.title_id
        ? [{ kind: "link" as const, label: "Ver conta a pagar", href: titleHref(payment.title_id, "payable") }]
        : []),
      ...(canSeeEmployees
        ? [{ kind: "link" as const, label: "Ver funcionário", href: employeeLink(payment.employee_id) }]
        : []),
      ...(canCancel && registered
        ? [{ kind: "destructive" as const, label: "Cancelar pagamento", onSelect: cancel }]
        : []),
    ];
  };
}

function EmployeePaymentsList() {
  const canCreate = useCan("employee_payment:create");
  const canReadPartners = useCan("partner:read");
  const periodRef = useRef<HTMLDivElement>(null);
  const areaRef = useRef<HTMLDivElement>(null);
  const pagination = usePaginationParams();
  const { filters, setFilters, clearFilters, activeKeys } = useListFilters(paymentFilters);
  const employeeChipName = usePartnerChipName(filters.funcionario);
  const months = useMonthPeriodParams({ defaultPreset: DEFAULT_PAYMENT_MONTHS, allowAll: true });
  const [currentMonth] = useState(() => currentMonthInBrasilia());
  const [today] = useState(() => todayInBrasilia());
  const status = filters.situacao === "todas" ? null : (filters.situacao ?? "registered");
  const params: EmployeePaymentListParams = {
    ...pagination.apiParams,
    ...months.apiParams(currentMonth),
    ...(filters.funcionario ? { employee_id: filters.funcionario } : {}),
    ...(filters.tipo ? { kind: filters.tipo } : {}),
    ...(status ? { status } : {}),
    ...(filters.origem ? { origin: filters.origem } : {}),
  };
  const payments = useEmployeePayments(params);
  const actionsFor = useEmployeePaymentActions();
  const [canceling, setCanceling] = useState<EmployeePayment | null>(null);
  const [confirming, setConfirming] = useState(false);
  const [canceled, setCanceled] = useState(false);
  const total = payments.data?.meta.total;
  const totals = payments.data?.meta.totals;
  const polite = usePoliteText(
    payments.data && !payments.isPlaceholderData && totals
      ? `${employeePaymentCountText(total ?? 0)}, total ${formatMoney(totals.amount)}`
      : "",
  );

  if (isForbidden(payments.error)) return <ForbiddenState />;

  const monthsChanged = months.value.preset !== DEFAULT_PAYMENT_MONTHS;
  const isFiltered = activeKeys.length > 0 || monthsChanged;

  const clearAll = () => {
    clearFilters();
    months.setValue({ preset: DEFAULT_PAYMENT_MONTHS, from: null, to: null });
  };

  const menuLabel = (payment: EmployeePayment) =>
    `Ações do pagamento de ${employeePaymentKindLabel(payment.kind)} de ${employeeName(payment)}`;
  const actions = (payment: EmployeePayment) =>
    actionsFor(payment, () => {
      setCanceled(false);
      setCanceling(payment);
      setConfirming(true);
    });
  const createLink = canCreate ? (
    <CreateLink href={OPERATION_PATHS.newEmployeePayment}>{EMPLOYEE_PAYMENTS_TEXTS.create}</CreateLink>
  ) : null;

  const muted = (payment: EmployeePayment) => (payment.status === "canceled" ? "text-muted-foreground" : undefined);

  const helper = createDataTableColumnHelper<EmployeePayment>();
  const columns = helper.columns([
    helper.display({
      id: "payment",
      header: "Pagamento",
      meta: { className: "whitespace-normal wrap-anywhere" },
      cell: (info) => (
        <span className={cn("flex flex-col", muted(info.row.original))}>
          <TextLink href={employeePaymentPath(info.row.original.id)} className="wrap-anywhere">
            {employeeName(info.row.original)}
          </TextLink>
          <span className="text-sm text-muted-foreground">
            {paymentKindLine(info.row.original.kind, info.row.original.days)}
          </span>
          {info.row.original.origin === "scheduled_salary" ? (
            <span className="text-sm text-muted-foreground">{AUTO_LAUNCH_TEXT}</span>
          ) : null}
          <span className="text-sm text-muted-foreground tabular-nums lg:hidden">
            {formatYearMonth(info.row.original.reference_month)}
          </span>
        </span>
      ),
    }),
    helper.display({
      id: "month",
      header: "Mês",
      meta: { className: "max-lg:hidden" },
      cell: (info) => (
        <span className={cn("tabular-nums", muted(info.row.original))}>
          {formatYearMonth(info.row.original.reference_month)}
        </span>
      ),
    }),
    helper.display({
      id: "amount",
      header: "Valor",
      meta: { align: "right" },
      cell: (info) => (
        <span className={muted(info.row.original)}>
          <PaymentValue payment={info.row.original} />
        </span>
      ),
    }),
    helper.display({
      id: "situation",
      header: "Situação",
      cell: (info) => <PaymentSituation payment={info.row.original} today={today} />,
    }),
    helper.display({
      id: "actions",
      header: "Ações",
      meta: { align: "right", hiddenHeader: true },
      cell: (info) => <RowActions label={menuLabel(info.row.original)} actions={actions(info.row.original)} />,
    }),
  ]);

  const empty = isFiltered ? (
    <FilteredEmpty description={EMPLOYEE_PAYMENTS_TEXTS.filteredText} onClear={clearAll} />
  ) : (
    <EmptyState
      icon={WalletCards}
      title={EMPLOYEE_PAYMENTS_TEXTS.emptyTitle}
      description={EMPLOYEE_PAYMENTS_TEXTS.emptyText}
      action={
        <div className="flex flex-wrap justify-center gap-2">
          <Button type="button" variant="outline" onClick={() => openPeriodControl(periodRef.current, areaRef.current)}>
            {EMPLOYEE_PAYMENTS_TEXTS.changePeriod}
          </Button>
          {createLink}
        </div>
      }
    />
  );

  const values: FilterValues = {
    months: months.value,
    funcionario: filters.funcionario,
    tipo: filters.tipo,
    situacao: filters.situacao,
    origem: filters.origem,
  };

  const apply = ({ months: nextMonths, ...rest }: FilterValues) => {
    setFilters(rest);
    if (nextMonths !== months.value) months.setValue(nextMonths);
  };

  const filterChips = phoneChips([
    {
      key: "meses",
      label: "Meses",
      value: monthsChanged ? monthPeriodLabel(months.value, "Meses") : null,
      onRemove: () => months.setValue({ preset: DEFAULT_PAYMENT_MONTHS, from: null, to: null }),
    },
    {
      key: "funcionario",
      label: "Funcionário",
      value: canReadPartners ? employeeChipName : null,
      onRemove: () => setFilters({ funcionario: null }),
    },
    {
      key: "tipo",
      label: "Tipo",
      value: KIND_OPTIONS.find((option) => option.value === filters.tipo)?.label ?? null,
      onRemove: () => setFilters({ tipo: null }),
    },
    {
      key: "situacao",
      label: "Situação",
      value: filters.situacao === "todas" ? "Todos" : filters.situacao === "canceled" ? "Cancelados" : null,
      onRemove: () => setFilters({ situacao: null }),
    },
    {
      key: "origem",
      label: "Origem",
      value: ORIGIN_OPTIONS.find((option) => option.value === filters.origem)?.label ?? null,
      onRemove: () => setFilters({ origem: null }),
    },
  ]);

  const filterArea: ReactNode = (
    <div ref={areaRef}>
      <FilterBar<FilterValues>
        values={values}
        onChange={apply}
        renderFilters={(draft, change) => (
          <>
            <FilterField kind="period">
              <div ref={periodRef}>
                <MonthRangeFilter value={draft.months} active={draft.months.preset !== DEFAULT_PAYMENT_MONTHS} allowAll onChange={(next) => change({ months: next })} />
              </div>
            </FilterField>
            <FilterField kind="combobox">
              {canReadPartners ? (
                <PartnerCombobox
                  variant="filter"
                  type="employee"
                  label="Funcionário"
                  allLabel="Todos"
                  allOptionLabel="Todos os funcionários"
                  value={draft.funcionario}
                  onChange={(funcionario) => change({ funcionario })}
                />
              ) : (
                <p className="text-sm text-muted-foreground">Você não tem permissão para ver os parceiros.</p>
              )}
            </FilterField>
            <FilterField kind="select">
              <FilterSelect
                label="Tipo"
                allLabel="Todos"
                allOptionLabel="Todos os tipos"
                options={KIND_OPTIONS}
                value={draft.tipo}
                onChange={(next) =>
                  change({ tipo: EMPLOYEE_PAYMENT_KINDS.find((kind) => kind === next) ?? null })
                }
              />
            </FilterField>
            <FilterField kind="select">
              <FilterSelect
                label="Situação"
                allLabel="Todos"
                options={STATUS_OPTIONS}
                value={draft.situacao === "todas" ? null : (draft.situacao ?? "registered")}
                active={draft.situacao === "canceled"}
                onChange={(next) =>
                  change({ situacao: next === null ? "todas" : next === "canceled" ? "canceled" : null })
                }
              />
            </FilterField>
            <FilterField kind="select">
              <FilterSelect
                label="Origem"
                allLabel="Todas"
                allOptionLabel="Todas as origens"
                options={ORIGIN_OPTIONS}
                value={draft.origem}
                onChange={(next) => change({ origem: ORIGIN_VALUES.find((origin) => origin === next) ?? null })}
              />
            </FilterField>
          </>
        )}
        chips={filterChips}
        filterCount={5}
        activeCount={activeKeys.length + (monthsChanged ? 1 : 0)}
        isFiltered={isFiltered}
        onClear={clearAll}
      />
    </div>
  );

  return (
    <div className="flex flex-col">
      <PageHeader
        title={EMPLOYEE_PAYMENTS_TEXTS.title}
        count={<ListCount text={total === undefined ? null : employeePaymentCountText(total)} />}
        description={EMPLOYEE_PAYMENTS_TEXTS.description}
        primaryAction={createLink}
      />
      <EmployeePaymentsNav />
      <div className="mb-4 flex flex-col gap-3">{filterArea}</div>
      {totals && total !== undefined && filters.situacao !== "canceled" && total > 0 ? (
        <p className={cn("mb-4 text-sm tabular-nums", payments.isPlaceholderData && "opacity-60")}>
          {totalLineText(totals.amount, status === "registered" ? total : null)}
        </p>
      ) : null}
      <p role="status" className="sr-only">
        {polite}
      </p>
      <DataTable<EmployeePayment>
        caption={EMPLOYEE_PAYMENTS_TEXTS.caption}
        columns={columns}
        data={payments.data?.data}
        total={total}
        getRowId={(payment) => payment.id}
        isPending={payments.isPending}
        isFetching={payments.isFetching}
        error={payments.error}
        onRetry={() => void payments.refetch()}
        empty={empty}
        pagination={{
          page: pagination.page,
          perPage: pagination.perPage,
          onPageChange: pagination.setPage,
          onPerPageChange: pagination.setPerPage,
        }}
        mobileRow={(payment) => (
          <div className={cn("flex flex-col gap-1", muted(payment))}>
            <div className="flex items-start justify-between gap-3">
              <TextLink href={employeePaymentPath(payment.id)} className="min-h-11 min-w-0 pt-2.5 wrap-anywhere">
                {employeeName(payment)}
              </TextLink>
              <RowActions label={menuLabel(payment)} actions={actions(payment)} />
            </div>
            <span className="text-sm text-muted-foreground">
              {`${paymentKindLine(payment.kind, payment.days)} · ${formatYearMonth(payment.reference_month)}`}
            </span>
            {payment.origin === "scheduled_salary" ? (
              <span className="text-sm text-muted-foreground">{AUTO_LAUNCH_TEXT}</span>
            ) : null}
            <span className="self-start text-sm">
              <PaymentValue payment={payment} />
            </span>
            <PaymentSituation payment={payment} today={today} />
          </div>
        )}
      />
      <CancelEmployeePaymentDialog
        target={canceling}
        open={confirming}
        onOpenChange={setConfirming}
        onCanceled={() => setCanceled(true)}
        onCloseAutoFocus={(event) => {
          if (!canceled) return;
          event.preventDefault();
          focusPageHeading();
        }}
      />
    </div>
  );
}

export function EmployeePaymentsPage() {
  const canRead = useCan("employee_payment:read");
  return canRead ? <EmployeePaymentsList /> : <ForbiddenState />;
}
