"use client";

import { HardHat, UserX } from "lucide-react";
import { parseAsString, parseAsStringLiteral } from "nuqs";
import { useState } from "react";

import { DataTable, createDataTableColumnHelper } from "@/components/shared/data-table";
import { EmptyState } from "@/components/shared/empty-state";
import { FilterBar } from "@/components/shared/filter-bar";
import { FilterField } from "@/components/shared/filter-field";
import { FilterSelect } from "@/components/shared/filter-select";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { DateTime, EmptyValue } from "@/components/shared/formatted-values";
import { LoadingState } from "@/components/shared/loading-state";
import { PageHeader } from "@/components/shared/page-header";
import { Button } from "@/components/ui/button";
import { useCan, useIsOwner } from "@/lib/account/active-company-context";
import { focusPageHeading } from "@/lib/focus-page-heading";
import { useListFilters, usePaginationParams } from "@/lib/list-params";
import { usePageError } from "@/lib/page-hold";

import { EMPLOYEES_PAGE_SIZE, useEmployees, type Employee } from "../api/employees";
import {
  NEW_EMPLOYEE_PATH,
  REMOVED_PERSON,
  editEmployeeHref,
  employeeCountText,
  employeeHref,
  employeeTimeHref,
  historyHref,
  lastDayText,
  nameOf,
  paymentsHref,
  startedText,
} from "../lib/labels";
import { isForbidden } from "../lib/page-errors";
import { useReadAfterTermination } from "../lib/read-after-termination";
import { ActionsMenu, type MenuEntry } from "@/components/shared/actions-menu";
import { EmployeeAccessDialog, type AccessMode } from "./employee-access-dialog";
import { AccessText, needsAccess } from "./employee-access-text";
import { EmployeeTerminateDialog } from "./employee-terminate-dialog";
import { CreateLink, FilteredEmpty, FoundAnnouncement } from "@/components/shared/list-parts";
import { RemoveEmployeeDialog } from "./remove-employee-dialog";
import { KindBadge, SituationBadge } from "./staff-badges";
import { TextLink } from "@/components/shared/text-link";

const PAGE_SIZES = [EMPLOYEES_PAGE_SIZE] as const;
const STATUSES = ["active", "terminated", "all"] as const;
const KINDS = ["registered", "contractor", "day_laborer"] as const;

const filters = {
  situacao: parseAsStringLiteral(STATUSES).withDefault("active"),
  tipo: parseAsStringLiteral(KINDS),
  parceiro: parseAsString,
};

type Dialog = { kind: "access"; mode: AccessMode } | { kind: "terminate" } | { kind: "remove" };

export function useEmployeeEntries() {
  const isOwner = useIsOwner();
  const canUpdate = useCan("employee:update");
  const canDelete = useCan("employee:delete");
  const canCreateMember = useCan("member:create");
  const canUpdatePunches = useCan("time_punch:update");
  const canReadTime = useCan("time_punch:read");
  const canReadPayments = useCan("employee_payment:read");
  const canSeeHistory = useCan("change_record:read");
  return (employee: Employee, open: (dialog: Dialog) => void): MenuEntry[] => [
    { kind: "link", label: "Ver", href: employeeHref(employee.id) },
    ...(canUpdate ? [{ kind: "link" as const, label: "Editar", href: editEmployeeHref(employee.id) }] : []),
    ...(canReadTime ? [{ kind: "link" as const, label: "Ver ponto", href: employeeTimeHref(employee.id) }] : []),
    ...((isOwner || (canUpdate && canCreateMember && canUpdatePunches)) && needsAccess(employee)
      ? [
          {
            kind: "action" as const,
            label: "Dar acesso",
            onSelect: () => open({ kind: "access", mode: employee.user_id ? "again" : "give" }),
          },
        ]
      : []),
    ...(canReadPayments
      ? [{ kind: "link" as const, label: "Ver pagamentos", href: paymentsHref(employee.partner_id) }]
      : []),
    ...(canSeeHistory ? [{ kind: "link" as const, label: "Ver histórico", href: historyHref(employee.id) }] : []),
    ...(canUpdate && employee.terminated_on === null
      ? [{ kind: "action" as const, label: "Desligar", onSelect: () => open({ kind: "terminate" }) }]
      : []),
    ...(canDelete ? [{ kind: "destructive" as const, label: "Remover", onSelect: () => open({ kind: "remove" }) }] : []),
  ];
}

function NameLink({ employee }: { employee: Employee }) {
  if (employee.partner_name === null) {
    return (
      <TextLink href={employeeHref(employee.id)} className="text-muted-foreground">
        {REMOVED_PERSON}
      </TextLink>
    );
  }
  return <TextLink href={employeeHref(employee.id)}>{employee.partner_name}</TextLink>;
}

function Situation({ employee }: { employee: Employee }) {
  const lastDay = employee.status === "active" ? lastDayText(employee) : null;
  return (
    <span className="flex flex-col items-start gap-1">
      <SituationBadge employee={employee} />
      {lastDay ? <span className="text-sm text-muted-foreground">{lastDay}</span> : null}
    </span>
  );
}

function useHasAnyEmployee(enabled: boolean) {
  const any = useEmployees({ status: "all", per_page: 1 }, { enabled });
  return any.data ? any.data.meta.total > 0 : null;
}

function EmployeesList() {
  const canCreate = useCan("employee:create");
  const pagination = usePaginationParams();
  const { filters: values, setFilters, clearFilters } = useListFilters(filters);
  const employees = useEmployees({
    status: values.situacao,
    kind: values.tipo ?? undefined,
    partner_id: values.parceiro ?? undefined,
    page: pagination.page,
    per_page: EMPLOYEES_PAGE_SIZE,
  });
  const employeesError = usePageError(employees);
  const readAfterTermination = useReadAfterTermination(employees.data?.data ?? []);
  const entriesFor = useEmployeeEntries();
  const [target, setTarget] = useState<Employee | null>(null);
  const [dialog, setDialog] = useState<Dialog | null>(null);
  const [removed, setRemoved] = useState(false);
  const total = employees.data?.meta.total;
  const narrowed = values.tipo !== null || values.parceiro !== null;
  const defaultEmpty = total === 0 && !narrowed && values.situacao === "active";
  const hasAny = useHasAnyEmployee(defaultEmpty);

  if (isForbidden(employeesError)) return <ForbiddenState />;

  const open = (employee: Employee) => (next: Dialog) => {
    setRemoved(false);
    setTarget(employee);
    setDialog(next);
  };
  const closeDialog = (isOpen: boolean) => {
    if (!isOpen) setDialog(null);
  };
  const clear = () => {
    clearFilters();
  };

  const helper = createDataTableColumnHelper<Employee>();
  const columns = helper.columns([
    helper.display({
      id: "name",
      header: "Nome",
      meta: { className: "whitespace-normal" },
      cell: (info) => <NameLink employee={info.row.original} />,
    }),
    helper.display({ id: "kind", header: "Tipo", cell: (info) => <KindBadge kind={info.row.original.kind} /> }),
    helper.display({
      id: "job",
      header: "Função",
      meta: { className: "whitespace-normal" },
      cell: (info) => info.row.original.job_title || <EmptyValue />,
    }),
    helper.display({
      id: "since",
      header: "Desde",
      meta: { align: "right" },
      cell: (info) => <DateTime value={info.row.original.admitted_on} format="date" className="tabular-nums" />,
    }),
    helper.display({ id: "situation", header: "Situação", cell: (info) => <Situation employee={info.row.original} /> }),
    helper.display({ id: "access", header: "Acesso", cell: (info) => <AccessText employee={info.row.original} /> }),
    helper.display({
      id: "actions",
      header: "Ações",
      meta: { align: "right", hiddenHeader: true },
      cell: (info) => (
        <ActionsMenu
          label={`Ações de ${nameOf(info.row.original)}`}
          entries={entriesFor(info.row.original, open(info.row.original))}
        />
      ),
    }),
  ]);

  const createLink = canCreate ? <CreateLink href={NEW_EMPLOYEE_PATH}>Cadastrar funcionário</CreateLink> : null;
  const empty = narrowed || values.situacao !== "active" ? (
    <FilteredEmpty description="Nenhum funcionário corresponde ao filtro escolhido." onClear={clear} />
  ) : hasAny ? (
    <EmptyState
      icon={UserX}
      title="Nenhum funcionário ativo"
      description="Todos os funcionários desta companhia foram desligados."
      action={
        <Button type="button" variant="outline" onClick={() => setFilters({ situacao: "terminated" })}>
          Ver desligados
        </Button>
      }
    />
  ) : (
    <EmptyState
      icon={HardHat}
      title="Nenhum funcionário cadastrado"
      description="Cadastre quem trabalha na companhia, registrado ou diarista. Com o celular dele ligado ao cadastro, ele registra o ponto e vê o que é dele pelo celular."
      action={createLink}
    />
  );

  return (
    <div className="flex flex-col">
      <PageHeader
        title="Funcionários"
        count={total === undefined ? undefined : employeeCountText(total)}
        primaryAction={createLink}
      />
      <FoundAnnouncement text={total === undefined ? "" : `${employeeCountText(total)} ${total === 1 ? "encontrado" : "encontrados"}`} />
      <div className="mb-4 flex flex-col gap-3">
        <FilterBar<{ situacao: string | null; tipo: string | null }>
          values={{ situacao: values.situacao, tipo: values.tipo }}
          onChange={(next) =>
            setFilters({
              situacao: STATUSES.find((status) => status === next.situacao) ?? null,
              tipo: KINDS.find((kind) => kind === next.tipo) ?? null,
            })
          }
          renderFilters={(current, change) => (
            <>
              <FilterField kind="select">
                <FilterSelect
                  label="Situação"
                  value={current.situacao}
                  onChange={(situacao) => change({ situacao: situacao ?? "active" })}
                  allLabel="Ativos"
                  allOptionLabel="Ativos"
                  options={[
                    { value: "terminated", label: "Desligados" },
                    { value: "all", label: "Todos" },
                  ]}
                />
              </FilterField>
              <FilterField kind="select">
                <FilterSelect
                  label="Tipo"
                  value={current.tipo}
                  onChange={(tipo) => change({ tipo })}
                  allOptionLabel="Todos os tipos"
                  options={[
                    { value: "registered", label: "Registrado" },
                    { value: "contractor", label: "PJ" },
                    { value: "day_laborer", label: "Diarista" },
                  ]}
                />
              </FilterField>
            </>
          )}
          chips={
            values.parceiro
              ? [{ key: "parceiro", label: "Só este funcionário", onRemove: () => setFilters({ parceiro: null }) }]
              : []
          }
          filterCount={2}
          activeCount={(values.situacao !== "active" ? 1 : 0) + (values.tipo ? 1 : 0)}
          isFiltered={narrowed || values.situacao !== "active"}
          onClear={clear}
        />
      </div>
      {employees.isPending ? (
        <LoadingState rows={3} mobileRows={3} />
      ) : (
        <DataTable<Employee>
          caption="Lista de funcionários"
          columns={columns}
          data={employees.data?.data}
          total={total}
          getRowId={(employee) => employee.id}
          isPending={employees.isPending}
          isFetching={employees.isFetching}
          error={employees.error}
          onRetry={() => void employees.refetch()}
          empty={defaultEmpty && hasAny === null ? <LoadingState rows={1} mobileRows={1} /> : empty}
          pagination={{
            page: pagination.page,
            perPage: EMPLOYEES_PAGE_SIZE,
            pageSizes: PAGE_SIZES,
            onPageChange: pagination.setPage,
            onPerPageChange: () => undefined,
          }}
          mobileRow={(employee) => (
            <div className="flex items-start justify-between gap-3">
              <div className="flex min-w-0 flex-col gap-1">
                <NameLink employee={employee} />
                <span className="text-sm text-muted-foreground">
                  {[employee.job_title, startedText(employee)].filter(Boolean).join(" · ")}
                </span>
                <span className="flex flex-wrap gap-1">
                  <KindBadge kind={employee.kind} />
                </span>
                <Situation employee={employee} />
                <AccessText employee={employee} />
              </div>
              <ActionsMenu label={`Ações de ${nameOf(employee)}`} entries={entriesFor(employee, open(employee))} />
            </div>
          )}
        />
      )}
      <EmployeeAccessDialog
        employee={target}
        mode={dialog?.kind === "access" ? dialog.mode : "give"}
        open={dialog?.kind === "access"}
        onOpenChange={closeDialog}
        onRefresh={() => void employees.refetch()}
      />
      <EmployeeTerminateDialog
        employee={target}
        open={dialog?.kind === "terminate"}
        onOpenChange={closeDialog}
        onGone={() => void employees.refetch()}
        onRefresh={() => void employees.refetch()}
        onTerminated={readAfterTermination}
      />
      <RemoveEmployeeDialog
        target={target}
        open={dialog?.kind === "remove"}
        onOpenChange={closeDialog}
        onRemoved={() => setRemoved(true)}
        onGone={() => void employees.refetch()}
        onTerminate={(employee) => {
          setTarget(employee);
          setDialog({ kind: "terminate" });
        }}
        onCloseAutoFocus={(event) => {
          if (!removed) return;
          event.preventDefault();
          focusPageHeading();
        }}
      />
    </div>
  );
}

export function EmployeesPage() {
  const canRead = useCan("employee:read");
  return canRead ? <EmployeesList /> : <ForbiddenState />;
}
