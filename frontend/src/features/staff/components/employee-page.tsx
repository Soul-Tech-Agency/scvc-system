"use client";

import { ChevronDown, Info, Smartphone, TriangleAlert } from "lucide-react";
import Link from "next/link";
import { useRouter } from "next/navigation";
import { useState, type ReactNode } from "react";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { DocumentTitle } from "@/components/shared/document-title";
import { ErrorAlert } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { DateTime, Document, EmptyValue, Phone } from "@/components/shared/formatted-values";
import { LabeledValue, LabeledValueList } from "@/components/shared/labeled-value";
import { NotFoundState } from "@/components/shared/not-found-state";
import { PageBreadcrumb } from "@/components/shared/page-breadcrumb";
import { PageHeader } from "@/components/shared/page-header";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import { Skeleton } from "@/components/ui/skeleton";
import { useCan, useIsOwner } from "@/lib/account/active-company-context";
import { errorMessage } from "@/lib/api/api-error";
import { formatCalendarDate } from "@/lib/formatters";
import { notify } from "@/lib/notify";
import { usePageError } from "@/lib/page-hold";

import { useCostCenters } from "../api/cost-centers";
import {
  useEmployee,
  useMembers,
  usePartnerOf,
  useUpdateEmployee,
  type Employee,
  type Member,
} from "../api/employees";
import {
  EMPLOYEES_PATH,
  KIND_LABELS,
  MEMBERS_PATH,
  READ_ONLY_TEXT,
  editEmployeeHref,
  employeeHref,
  employeeTimeHref,
  endLabel,
  historyHref,
  isDayLaborer,
  isStillWorking,
  nameOf,
  paymentsHref,
  showsWithoutPunches,
  startLabel,
  startedText,
} from "../lib/labels";
import { isForbidden, isNotFound } from "../lib/page-errors";
import { useReadAfterRelease } from "../api/time-clock-access";
import { useReadAfterTermination } from "../lib/read-after-termination";
import { todayIn } from "../lib/time";
import { stillHasAccess, stillHasAccessText, undoText } from "../lib/termination";
import { AbsenceDialog } from "./absence-dialog";
import { REMOVED_SECTOR } from "./cost-center-field";
import { EmployeeAccessDialog, type AccessMode } from "./employee-access-dialog";
import { EmployeeChangeKindDialog, kindsToChange } from "./employee-change-kind-dialog";
import { EmployeeTerminateDialog } from "./employee-terminate-dialog";
import { RemoveEmployeeDialog } from "./remove-employee-dialog";
import { SalaryLaunchesSection } from "./salary-launches-section";
import { KindBadge, SituationBadge } from "./staff-badges";
import { TimeClockAccessSection, readyText } from "./time-clock-access-section";
import { WorkScheduleDialog } from "./work-schedule-dialog";
import { hasFixedSalary } from "../lib/salary";
import { useSalaryAccess } from "../lib/salary-access";
import { TextLink } from "@/components/shared/text-link";

const TRAIL = [{ label: "Funcionários", href: EMPLOYEES_PATH }] as const;

type Open =
  | { kind: "access"; mode: AccessMode }
  | { kind: "schedule" }
  | { kind: "absence" }
  | { kind: "change-kind" }
  | { kind: "terminate" }
  | { kind: "undo" }
  | { kind: "remove" }
  | { kind: "unlink" };

function Sector({ id }: { id: string | null }) {
  const centers = useCostCenters({ enabled: id !== null });
  if (id === null) return <EmptyValue />;
  if (!centers.data) return centers.isError ? "Não foi possível carregar o setor." : "Carregando…";
  return centers.data.find((center) => center.id === id)?.name ?? REMOVED_SECTOR;
}

function usePermissions() {
  const isOwner = useIsOwner();
  const canUpdate = useCan("employee:update");
  const canCreate = useCan("employee:create");
  const canUpdatePartner = useCan("partner:update");
  const canDelete = useCan("employee:delete");
  const canCreateMember = useCan("member:create");
  const canReadMembers = useCan("member:read");
  const canUpdatePunches = useCan("time_punch:update");
  const canLinkAccount = isOwner || (canUpdate && canUpdatePunches);
  return {
    canUpdate,
    canChangeKind: canUpdate && canCreate,
    canUpdatePartner,
    canDelete,
    canGiveAccess: canLinkAccount && (isOwner || canCreateMember),
    canLinkAccount,
    canReadMembers,
    canReadTime: useCan("time_punch:read"),
    canUpdatePunches,
    canReadPayments: useCan("employee_payment:read"),
    canSeeHistory: useCan("change_record:read"),
    canReadPartner: useCan("partner:read"),
    canReadAccounts: useCan("partner_payment_account:read"),
  };
}

function Section({ id, title, children }: { id: string; title: string; children: ReactNode }) {
  return (
    <section aria-labelledby={id} className="flex flex-col gap-3">
      <h2 id={id} tabIndex={-1} className="text-lg font-semibold outline-none">
        {title}
      </h2>
      {children}
    </section>
  );
}

function focusSection(id: string) {
  document.getElementById(id)?.focus();
}

function AccessSection({
  employee,
  member,
  open,
  onRefetch,
}: {
  employee: Employee;
  member: Member | null;
  open: (next: Open) => void;
  onRefetch: () => void;
}) {
  const permissions = usePermissions();
  const { released, onReleased } = useReadAfterRelease(employee);
  const button = "max-sm:w-full";
  const canInvite = permissions.canGiveAccess && employee.status === "active" && employee.partner_name !== null;
  if (employee.user_id === null) {
    const giveAccess = permissions.canGiveAccess ? (
      <Button
        type="button"
        variant={canInvite ? "outline" : "default"}
        className={button}
        onClick={() => open({ kind: "access", mode: "give" })}
      >
        Dar acesso
      </Button>
    ) : null;
    const withoutAccess = (
      <div className="flex flex-col items-start gap-2">
        <p>Sem acesso. Este funcionário não usa o sistema.</p>
        {canInvite ? null : giveAccess}
        <p className="text-sm text-muted-foreground">Para dar acesso, a pessoa se cadastra primeiro no celular dela.</p>
        {isDayLaborer(employee) ? (
          <>
            <p className="text-sm text-muted-foreground">
              Sem acesso, ele não bate o ponto no sistema: os dias dele ficam nas diárias pagas.
            </p>
            {permissions.canReadPayments ? (
              <TextLink
                href={`/financeiro/pagamentos-a-funcionarios?funcionario=${employee.partner_id}&tipo=daily_wage&periodo=todos`}
              >
                Ver as diárias
              </TextLink>
            ) : null}
          </>
        ) : null}
      </div>
    );
    if (!canInvite) return withoutAccess;
    return (
      <TimeClockAccessSection
        employee={employee}
        onReleased={onReleased}
        onLinked={() => focusSection("acesso")}
        onRefresh={onRefetch}
        giveAccess={giveAccess}
      >
        {withoutAccess}
      </TimeClockAccessSection>
    );
  }
  if (released?.state === "not_a_member") return <Skeleton className="h-24" />;
  if (employee.user_is_member === false && !released) {
    return (
      <div className="flex flex-col items-start gap-3">
        <Alert variant="warning">
          <TriangleAlert aria-hidden="true" />
          <AlertDescription>
            A conta ligada a este funcionário não é mais membro da companhia, então ele não entra.
          </AlertDescription>
        </Alert>
        {permissions.canGiveAccess ? (
          <Button type="button" className={button} onClick={() => open({ kind: "access", mode: "again" })}>
            Dar acesso de novo
          </Button>
        ) : null}
      </div>
    );
  }
  return (
    <div className="flex flex-col items-start gap-2">
      <p className="inline-flex items-center gap-2">
        <Smartphone aria-hidden="true" className="size-4 shrink-0" />
        {canInvite ? (
          <span>{readyText(released?.phone ?? employee.user_phone, employee.admitted_on > todayIn() ? employee.admitted_on : null)}</span>
        ) : (
          <span>
            Acesso pelo celular <Phone value={employee.user_phone} />
          </span>
        )}
      </p>
      <p className="text-sm text-muted-foreground">Ele abre o sistema no celular e vê só o que é dele.</p>
      {stillHasAccess(employee) ? (
        <p className="text-sm">{stillHasAccessText(employee)}</p>
      ) : null}
      <div className="flex w-full flex-col gap-2 sm:flex-row sm:flex-wrap sm:items-center">
        {member ? <TextLink href={`${MEMBERS_PATH}/${member.id}`}>Ver as permissões</TextLink> : null}
        {permissions.canGiveAccess ? (
          <Button
            type="button"
            variant="outline"
            className={button}
            onClick={() => open({ kind: "access", mode: "switch" })}
          >
            Trocar a conta
          </Button>
        ) : null}
        {permissions.canLinkAccount ? (
          <Button type="button" variant="outline" className={button} onClick={() => open({ kind: "unlink" })}>
            Desfazer o vínculo
          </Button>
        ) : null}
      </div>
    </div>
  );
}

function MoreActions({ employee, open }: { employee: Employee; open: (next: Open) => void }) {
  const permissions = usePermissions();
  const { canSet } = useSalaryAccess();
  const item = "max-md:min-h-11";
  const canChangeKind =
    permissions.canChangeKind && employee.terminated_on === null && kindsToChange(employee.kind, canSet).length > 0;
  const canRegisterTime = permissions.canUpdatePunches && employee.kind === "registered";
  const entries = [
    canRegisterTime && permissions.canReadTime ? (
      <DropdownMenuItem key="schedule" className={item} onSelect={() => open({ kind: "schedule" })}>
        Horário previsto
      </DropdownMenuItem>
    ) : null,
    canRegisterTime ? (
      <DropdownMenuItem key="absence" className={item} onSelect={() => open({ kind: "absence" })}>
        Registrar ausência
      </DropdownMenuItem>
    ) : null,
    canChangeKind ? (
      <DropdownMenuItem key="change-kind" className={item} onSelect={() => open({ kind: "change-kind" })}>
        Mudar tipo
      </DropdownMenuItem>
    ) : null,
    permissions.canUpdate && employee.terminated_on === null ? (
      <DropdownMenuItem key="terminate" className={item} onSelect={() => open({ kind: "terminate" })}>
        Desligar
      </DropdownMenuItem>
    ) : null,
    permissions.canUpdate && employee.terminated_on !== null ? (
      <DropdownMenuItem key="undo" className={item} onSelect={() => open({ kind: "undo" })}>
        Desfazer o desligamento
      </DropdownMenuItem>
    ) : null,
    permissions.canReadPayments ? (
      <DropdownMenuItem key="payments" asChild className={item}>
        <Link href={paymentsHref(employee.partner_id)}>Ver pagamentos</Link>
      </DropdownMenuItem>
    ) : null,
    permissions.canSeeHistory ? (
      <DropdownMenuItem key="history" asChild className={item}>
        <Link href={historyHref(employee.id)}>Ver histórico</Link>
      </DropdownMenuItem>
    ) : null,
  ].filter((entry) => entry !== null);
  if (entries.length === 0 && !permissions.canDelete) return null;
  return (
    <DropdownMenu>
      <DropdownMenuTrigger asChild>
        <Button type="button" variant="outline" className="max-sm:w-full">
          Mais ações
          <ChevronDown aria-hidden="true" data-icon="inline-end" />
        </Button>
      </DropdownMenuTrigger>
      <DropdownMenuContent align="end" className="min-w-52">
        {entries}
        {permissions.canDelete ? (
          <>
            {entries.length > 0 ? <DropdownMenuSeparator /> : null}
            <DropdownMenuItem variant="destructive" className={item} onSelect={() => open({ kind: "remove" })}>
              Remover funcionário
            </DropdownMenuItem>
          </>
        ) : null}
      </DropdownMenuContent>
    </DropdownMenu>
  );
}

function EmployeeDetails({ employee, onRefetch }: { employee: Employee; onRefetch: () => void }) {
  const router = useRouter();
  const permissions = usePermissions();
  const partner = usePartnerOf(employee.partner_id, { enabled: permissions.canReadPartner && employee.partner_name !== null });
  const members = useMembers({ enabled: permissions.canReadMembers && employee.user_id !== null });
  const update = useUpdateEmployee(employee.id);
  const [dialog, setDialog] = useState<Open | null>(null);
  const readAfterTermination = useReadAfterTermination([employee]);
  const member = members.data?.find((item) => item.user_id === employee.user_id) ?? null;
  const name = nameOf(employee);
  const purged = employee.partner_name === null;
  const dayLaborer = isDayLaborer(employee);
  const { canSee: canSeeSalary, canSet: canSetSalary } = useSalaryAccess();
  const canChange = permissions.canUpdate || permissions.canDelete || permissions.canGiveAccess;
  const closeDialog = (isOpen: boolean) => {
    if (!isOpen) setDialog(null);
  };
  const leave = () => router.push(EMPLOYEES_PATH);

  return (
    <div className="mx-auto flex w-full max-w-3xl flex-col gap-8">
      <DocumentTitle title={`${name} · Funcionários`} />
      <div className="flex flex-col gap-4">
        <PageHeader
          title={name}
          badges={
            <>
              <KindBadge kind={employee.kind} />
              <SituationBadge employee={employee} />
            </>
          }
          breadcrumb={<PageBreadcrumb trail={TRAIL} current={name} />}
          description={
            <span className="flex flex-col gap-2">
              <span>{[employee.job_title, startedText(employee)].filter(Boolean).join(" · ")}</span>
              {dayLaborer && employee.status === "active" ? (
                <span className="text-muted-foreground">
                  Diarista: continua ativo nos dias em que não vem. Desligue só quando ele não voltar.
                </span>
              ) : null}
            </span>
          }
          actions={
            <div className="flex w-full flex-col gap-2 sm:w-auto sm:flex-row">
              {permissions.canReadTime ? (
                <Button asChild variant="outline">
                  <Link href={employeeTimeHref(employee.id)}>Ver ponto</Link>
                </Button>
              ) : null}
              {permissions.canUpdate ? (
                <Button asChild variant="outline">
                  <Link href={editEmployeeHref(employee.id)}>Editar</Link>
                </Button>
              ) : null}
              <MoreActions employee={employee} open={setDialog} />
            </div>
          }
        />
        {isStillWorking(employee) && employee.terminated_on ? (
          <Alert variant="info" role="status">
            <Info aria-hidden="true" />
            <AlertDescription>
              {`Último dia de trabalho: ${formatCalendarDate(employee.terminated_on)}. A partir do dia seguinte ele aparece como Desligado.`}
            </AlertDescription>
          </Alert>
        ) : null}
        {!canChange ? (
          <Alert variant="info" role="status">
            <Info aria-hidden="true" />
            <AlertDescription>{READ_ONLY_TEXT}</AlertDescription>
          </Alert>
        ) : null}
      </div>

      <Section id="trabalho" title="Trabalho">
        <LabeledValueList>
          <LabeledValue
            label="Tipo"
            value={
              <span className="flex flex-col">
                {KIND_LABELS[employee.kind]}
                {dayLaborer ? (
                  <span className="text-sm text-muted-foreground">
                    Se ele for registrado (CLT), use Mudar tipo, em Mais ações.
                  </span>
                ) : null}
              </span>
            }
          />
          <LabeledValue label="Função" value={employee.job_title || <EmptyValue />} />
          <LabeledValue label={startLabel(employee.kind)} value={<DateTime value={employee.admitted_on} format="date" />} />
          <LabeledValue
            label={endLabel(employee.kind)}
            value={employee.terminated_on ? <DateTime value={employee.terminated_on} format="date" /> : <EmptyValue />}
          />
          <LabeledValue
            label="Ponto do dia"
            value={
              employee.expected_to_punch === null
                ? `Conforme o tipo: ${showsWithoutPunches(employee) ? "aparece mesmo sem marcação" : "aparece só quando bate o ponto"}`
                : showsWithoutPunches(employee)
                  ? "Aparece mesmo sem marcação"
                  : "Aparece só quando bate o ponto"
            }
          />
          {dayLaborer ? null : <LabeledValue label="Setor" value={<Sector id={employee.cost_center_id ?? null} />} />}
          <LabeledValue label="Observações" value={employee.notes || <EmptyValue />} />
        </LabeledValueList>
      </Section>

      {canSeeSalary && hasFixedSalary(employee.kind) ? (
        <Section id="salario-lancado" title="Salário lançado">
          <SalaryLaunchesSection employee={employee} canEdit={permissions.canUpdate && canSetSalary} />
        </Section>
      ) : null}

      <Section id="pessoa" title="A pessoa">
        {purged ? (
          <p>Os dados desta pessoa foram apagados.</p>
        ) : (
          <>
            <LabeledValueList>
              <LabeledValue label="Nome" value={name} />
              <LabeledValue label="CPF" value={<Document value={employee.partner_document} />} />
              <LabeledValue
                label="Celular"
                value={
                  partner.data && partner.data.phone ? (
                    <Phone value={partner.data.phone} />
                  ) : (
                    <span className="flex flex-wrap items-center gap-x-3">
                      <EmptyValue hiddenText={partner.data ? "Sem telefone" : "não informado"} />
                      {partner.data && permissions.canUpdatePartner ? (
                        <TextLink href={`/parceiros/${employee.partner_id}/editar`}>Adicionar celular</TextLink>
                      ) : null}
                    </span>
                  )
                }
              />
            </LabeledValueList>
            <div className="flex flex-wrap gap-x-4 gap-y-2">
              {permissions.canReadPartner ? (
                <TextLink href={`/parceiros/${employee.partner_id}`}>Ver o cadastro do parceiro</TextLink>
              ) : null}
              {permissions.canReadAccounts ? (
                <TextLink href={`/parceiros/${employee.partner_id}/contas-para-pagamento`}>
                  Ver as contas para pagamento
                </TextLink>
              ) : null}
            </div>
          </>
        )}
      </Section>

      <Section id="acesso" title="Acesso ao sistema">
        <AccessSection employee={employee} member={member} open={setDialog} onRefetch={onRefetch} />
      </Section>

      {permissions.canSeeHistory ? <TextLink href={historyHref(employee.id)}>Ver o histórico deste funcionário</TextLink> : null}

      <EmployeeAccessDialog
        employee={employee}
        mode={dialog?.kind === "access" ? dialog.mode : "give"}
        open={dialog?.kind === "access"}
        onOpenChange={closeDialog}
        onRefresh={onRefetch}
      />
      {dialog?.kind === "schedule" ? (
        <WorkScheduleDialog employeeId={employee.id} employeeName={name} onClose={() => setDialog(null)} />
      ) : null}
      {dialog?.kind === "absence" ? (
        <AbsenceDialog employeeId={employee.id} employeeName={name} date={todayIn()} onClose={() => setDialog(null)} />
      ) : null}
      {dialog?.kind === "change-kind" ? (
        <EmployeeChangeKindDialog
          employee={employee}
          onClose={() => setDialog(null)}
          onRefresh={onRefetch}
          onChanged={(changed) => {
            setDialog(null);
            router.push(employeeHref(changed.id));
          }}
        />
      ) : null}
      <EmployeeTerminateDialog
        employee={employee}
        open={dialog?.kind === "terminate"}
        onOpenChange={closeDialog}
        onGone={onRefetch}
        onRefresh={onRefetch}
        onTerminated={readAfterTermination}
      />
      <RemoveEmployeeDialog
        target={employee}
        open={dialog?.kind === "remove"}
        onOpenChange={closeDialog}
        onRemoved={leave}
        onGone={leave}
        onTerminate={() => setDialog({ kind: "terminate" })}
      />
      <ConfirmDialog
        open={dialog?.kind === "undo"}
        onOpenChange={closeDialog}
        title={`Desfazer o desligamento de ${name}?`}
        description={undoText(employee)}
        cancelLabel="Voltar"
        confirmLabel="Desfazer o desligamento"
        variant="default"
        codes={["employee_exists", "month_closed"]}
        onConfirm={async () => {
          await update.mutateAsync({ terminated_on: null, version: employee.version });
          notify.success("Desligamento desfeito.");
        }}
      />
      <ConfirmDialog
        open={dialog?.kind === "unlink"}
        onOpenChange={closeDialog}
        title={`Desfazer o vínculo de ${name} com a conta?`}
        description="A conta continua sendo membro da companhia. Para tirar o acesso dele, remova-o em Membros."
        confirmLabel="Desfazer o vínculo"
        onConfirm={async () => {
          await update.mutateAsync({ user_id: null, version: employee.version });
          notify.success("Vínculo desfeito.");
        }}
        onCloseAutoFocus={(event) => {
          if (employee.user_id !== null) return;
          event.preventDefault();
          focusSection("acesso");
        }}
      />
    </div>
  );
}

function EmployeeSkeleton() {
  return (
    <div className="mx-auto w-full max-w-3xl">
      <PageHeader title="Funcionário" breadcrumb={<PageBreadcrumb trail={TRAIL} current="Funcionário" />} />
      <div role="status" aria-busy="true" className="flex flex-col gap-8">
        <span className="sr-only">Carregando…</span>
        {Array.from({ length: 3 }, (_, index) => (
          <div key={index} className="flex flex-col gap-3">
            <Skeleton className="h-6 w-40" />
            <Skeleton className="h-24" />
          </div>
        ))}
      </div>
    </div>
  );
}

function EmployeeView({ id }: { id: string }) {
  const employee = useEmployee(id);
  const employeeError = usePageError(employee);
  if (employee.isPending) return <EmployeeSkeleton />;
  if (isForbidden(employeeError)) return <ForbiddenState />;
  if (isNotFound(employeeError)) return <NotFoundState listName="funcionários" listHref={EMPLOYEES_PATH} />;
  if (!employee.data) {
    return (
      <div className="mx-auto w-full max-w-3xl">
        <PageHeader title="Funcionário" breadcrumb={<PageBreadcrumb trail={TRAIL} current="Funcionário" />} />
        <ErrorAlert message={errorMessage(employee.error)} onRetry={() => void employee.refetch()} />
      </div>
    );
  }
  return <EmployeeDetails employee={employee.data} onRefetch={() => void employee.refetch()} />;
}

export function EmployeePage({ id }: { id: string }) {
  const canRead = useCan("employee:read");
  return canRead ? <EmployeeView id={id} /> : <ForbiddenState />;
}
