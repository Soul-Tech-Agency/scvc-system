"use client";

import { ChevronDown, Info, TriangleAlert } from "lucide-react";
import Link from "next/link";
import { parseAsString, useQueryState } from "nuqs";
import { Fragment, useState } from "react";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { ErrorAlert } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { DateTime, Money } from "@/components/shared/formatted-values";
import { PageHeader } from "@/components/shared/page-header";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import { Table, TableBody, TableCaption, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { useCan, useCanAny } from "@/lib/account/active-company-context";
import { isApiError } from "@/lib/api/api-error";
import { formatMoney, MINUS_SIGN } from "@/lib/formatters";
import { addMonths, currentMonthInBrasilia, isYearMonth } from "@/lib/month";
import { notify } from "@/lib/notify";
import { useMediaQuery } from "@/lib/use-media-query";

import { useCharges } from "../api/charges";
import { useRemoveGuide } from "../api/guides";
import { useRuns } from "../api/runs";
import type { ChargeGroupData, ChargeGuideData, EmployeeFgtsData, SocialSecurityData } from "../api/types";
import { competenceDate, formatCompetence } from "../lib/competence";
import { GUIDE_KIND_LABELS, RUN_TYPE_LABELS } from "../lib/labels";
import { PAYROLL_SETTINGS_PATH, newRunPath, payableTitlePath, runPath } from "../lib/paths";
import {
  PAYROLL_CREATE,
  PAYROLL_GUIDE_MANAGE,
  PAYROLL_READ,
  PAYROLL_SUMMARY_READ,
  PAYROLL_UPDATE,
} from "../lib/permissions";
import { CompetenceSelect } from "./competence-select";
import { GuideDialog, type GuideTarget } from "./guide-dialog";
import { DivergenceBadge } from "./payroll-badges";
import { ScrollTable } from "./scroll-table";

export const CHARGES_TEXTS = {
  title: "Encargos",
  recordGuide: "Registrar guia",
  editGuide: "Editar",
  editGuideLabel: (guide: string) => `Editar a guia ${guide}`,
  removeGuide: "Remover",
  removeGuideLabel: (guide: string) => `Remover a guia ${guide}`,
  removeTitle: (guide: string) => `Remover a guia ${guide}?`,
  removeBody: "Os encargos do mês voltam a usar a estimativa. A conta a pagar continua em Contas a pagar, sem mudar nada.",
  removeConfirm: "Remover guia",
  removed: "Guia removida.",
  profileMissing: (month: string) => `Não há perfil do empregador para ${month}. Sem ele os encargos não são estimados.`,
  openProfile: "Abrir perfil do empregador",
  noRun: (month: string) => `Não há folha registrada em ${month}. Registre a folha para estimar os encargos.`,
  recordRun: "Registrar folha",
  caption: (month: string) => `Encargos estimados e guias de ${month}`,
  withholdingsTitle: (thirteenth: boolean) => (thirteenth ? "Retenções dos funcionários do 13º" : "Retenções dos funcionários"),
  withholdingsCaption: (month: string, thirteenth: boolean) =>
    thirteenth ? `Retenções dos funcionários do 13º em ${month}` : `Retenções dos funcionários em ${month}`,
  withholdingsNote: "Valores descontados dos funcionários na folha. Não são custo do empregador.",
  costNote: "Os relatórios usam o valor da guia quando há guia; senão, a estimativa.",
  divergent: (group: string, value: string, above: boolean) =>
    `A guia de ${group} está ${value} ${above ? "acima" : "abaixo"} do estimado. Os relatórios usam o valor da guia.`,
  guidesTitle: "Guias do mês",
  removedInFinance: "Conta removida no financeiro",
  noBreakdown: "Guia sem discriminação por código de receita.",
  seeTitle: "Ver conta",
  seeTitleLabel: (guide: string) => `Ver conta da guia ${guide}`,
  noGuide: "sem guia",
  more: "a mais",
  less: "a menos",
  components: "Componentes",
  phoneCaption: (month: string) => `Encargos de ${month}`,
  loadError: "Não foi possível carregar os encargos.",
  fgtsCaption: "FGTS por funcionário",
  removedEmployee: "Funcionário removido",
  expand: (group: string) => `Mostrar detalhes de ${group}`,
};

function signed(cents: number): string {
  if (cents > 0) return `+${formatMoney(cents)}`;
  if (cents < 0) return `${MINUS_SIGN}${formatMoney(-cents)}`;
  return formatMoney(0);
}

function Difference({ cents }: { cents: number }) {
  return (
    <>
      {signed(cents)}
      {cents === 0 ? null : <span className="sr-only"> {cents > 0 ? CHARGES_TEXTS.more : CHARGES_TEXTS.less}</span>}
    </>
  );
}

function NoGuide() {
  return (
    <>
      <span aria-hidden="true">—</span>
      <span className="sr-only">{CHARGES_TEXTS.noGuide}</span>
    </>
  );
}

function guideName(guide: ChargeGuideData["guide"]): string {
  const base = `${GUIDE_KIND_LABELS[guide.guide_kind]} ${formatCompetence(guide.competence)}`;
  return guide.period === "thirteenth" ? `${base} · 13º` : base;
}

type GroupRow = {
  key: string;
  label: string;
  hidden?: string;
  group: ChargeGroupData | SocialSecurityData;
  components?: [string, number][];
};

function groupsOf(data: { fgts: ChargeGroupData; social_security: SocialSecurityData; social_security_thirteenth: SocialSecurityData | null }): GroupRow[] {
  const components = (security: SocialSecurityData): [string, number][] => [
    ["INSS patronal", security.employer_inss],
    ["RAT", security.rat],
    ["Terceiros", security.third_parties],
  ];
  return [
    { key: "fgts", label: "FGTS", group: data.fgts },
    {
      key: "social",
      label: "Previdência",
      hidden: "INSS patronal, RAT e terceiros",
      group: data.social_security,
      components: components(data.social_security),
    },
    ...(data.social_security_thirteenth
      ? [
          {
            key: "thirteenth",
            label: "Previdência do 13º",
            group: data.social_security_thirteenth,
            components: components(data.social_security_thirteenth),
          },
        ]
      : []),
  ];
}

function FgtsTable({ rows }: { rows: readonly EmployeeFgtsData[] }) {
  return (
    <Table>
      <TableCaption className="sr-only">{CHARGES_TEXTS.fgtsCaption}</TableCaption>
      <TableHeader>
        <TableRow>
          <TableHead scope="col">Funcionário</TableHead>
          <TableHead scope="col" className="text-right">FGTS do contador</TableHead>
          <TableHead scope="col" className="text-right">FGTS estimado</TableHead>
        </TableRow>
      </TableHeader>
      <TableBody>
        {rows.map((row) => (
          <TableRow key={row.employee_id}>
            <TableCell className={row.employee_purged ? "text-muted-foreground" : undefined}>
              {employeeName(row)}
            </TableCell>
            <TableCell className="text-right">
              <Money value={row.reported} />
            </TableCell>
            <TableCell className="text-right">
              <Money value={row.estimated} />
            </TableCell>
          </TableRow>
        ))}
      </TableBody>
    </Table>
  );
}

function employeeName(row: EmployeeFgtsData): string {
  return row.employee_purged || !row.employee_name ? CHARGES_TEXTS.removedEmployee : row.employee_name;
}

function GroupBlocks({ month, groups, fgtsByEmployee }: { month: string; groups: GroupRow[]; fgtsByEmployee: EmployeeFgtsData[] | null }) {
  return (
    <section aria-labelledby="charges-groups" className="flex flex-col gap-3">
      <h2 id="charges-groups" className="sr-only">
        {CHARGES_TEXTS.phoneCaption(month)}
      </h2>
      <ul aria-label={CHARGES_TEXTS.phoneCaption(month)} className="flex flex-col gap-3">
        {groups.map((row) => (
          <li key={row.key} className="flex flex-col gap-2 surface p-3">
            <h3 className="font-medium">
              {row.label}
              {row.hidden ? <span className="sr-only"> ({row.hidden})</span> : null}
            </h3>
            <dl className="grid grid-cols-2 gap-x-4 gap-y-1 text-sm">
              <dt className="text-muted-foreground">Estimado</dt>
              <dd className="text-right">
                <Money value={row.group.estimated} />
              </dd>
              <dt className="text-muted-foreground">Guia</dt>
              <dd className="text-right">{row.group.actual === null ? <NoGuide /> : <Money value={row.group.actual} />}</dd>
              <dt className="text-muted-foreground">Diferença</dt>
              <dd className="text-right tabular-nums">
                {row.group.difference === null ? <NoGuide /> : <Difference cents={row.group.difference} />}
              </dd>
              <dt className="text-muted-foreground">Situação</dt>
              <dd className="flex justify-end">
                <DivergenceBadge status={row.group.status} />
              </dd>
              <dt className="text-muted-foreground">Custo usado</dt>
              <dd className="text-right">{row.group.cost_basis === "guide" ? "Guia" : "Estimativa"}</dd>
            </dl>
            {row.components ? (
              <details className="text-sm">
                <summary className="min-h-11 cursor-pointer py-2">{CHARGES_TEXTS.components}</summary>
                <dl className="grid grid-cols-2 gap-x-4 gap-y-1">
                  {row.components.map(([label, value]) => (
                    <Fragment key={label}>
                      <dt className="text-muted-foreground">{label}</dt>
                      <dd className="text-right">
                        <Money value={value} />
                      </dd>
                    </Fragment>
                  ))}
                </dl>
              </details>
            ) : null}
            {row.key === "fgts" && fgtsByEmployee ? (
              <details className="text-sm">
                <summary className="min-h-11 cursor-pointer py-2">{CHARGES_TEXTS.fgtsCaption}</summary>
                <ul className="flex flex-col gap-2">
                  {fgtsByEmployee.map((employee) => (
                    <li key={employee.employee_id} className="flex flex-col">
                      <span className={employee.employee_purged ? "text-muted-foreground" : undefined}>{employeeName(employee)}</span>
                      <span className="text-muted-foreground">
                        FGTS do contador <Money value={employee.reported} /> · FGTS estimado <Money value={employee.estimated} />
                      </span>
                    </li>
                  ))}
                </ul>
              </details>
            ) : null}
          </li>
        ))}
      </ul>
      <p className="text-sm text-muted-foreground">{CHARGES_TEXTS.costNote}</p>
    </section>
  );
}

function GroupsTable({
  month,
  groups,
  fgtsByEmployee,
}: {
  month: string;
  groups: GroupRow[];
  fgtsByEmployee: EmployeeFgtsData[] | null;
}) {
  const [open, setOpen] = useState<Set<string>>(new Set());
  const toggle = (key: string) =>
    setOpen((current) => {
      const next = new Set(current);
      if (next.has(key)) next.delete(key);
      else next.add(key);
      return next;
    });
  return (
    <div className="flex flex-col gap-2">
      <ScrollTable label={CHARGES_TEXTS.caption(month)}>
        <TableCaption className="sr-only">{CHARGES_TEXTS.caption(month)}</TableCaption>
        <TableHeader>
          <TableRow>
            <TableHead scope="col">Encargo</TableHead>
            <TableHead scope="col" className="text-right">Estimado</TableHead>
            <TableHead scope="col" className="text-right">Guia</TableHead>
            <TableHead scope="col" className="text-right">Diferença</TableHead>
            <TableHead scope="col">Situação</TableHead>
            <TableHead scope="col">Custo usado</TableHead>
          </TableRow>
        </TableHeader>
        <TableBody>
          {groups.map((row) => {
            const expandable = row.key === "fgts" ? fgtsByEmployee !== null : Boolean(row.components);
            const isOpen = open.has(row.key);
            const difference = row.group.difference;
            return (
              <Fragment key={row.key}>
                <TableRow>
                  <TableHead scope="row">
                    {expandable ? (
                      <Button
                        type="button"
                        variant="ghost"
                        className="-ml-2 h-auto px-2 py-1 font-medium max-md:min-h-11"
                        aria-expanded={isOpen}
                        aria-label={CHARGES_TEXTS.expand(row.label)}
                        onClick={() => toggle(row.key)}
                      >
                        <ChevronDown aria-hidden="true" className={isOpen ? "rotate-180" : undefined} />
                        {row.label}
                      </Button>
                    ) : (
                      row.label
                    )}
                    {row.hidden ? <span className="sr-only"> ({row.hidden})</span> : null}
                  </TableHead>
                  <TableCell className="text-right">
                    <Money value={row.group.estimated} />
                  </TableCell>
                  <TableCell className="text-right">
                    {row.group.actual === null ? <NoGuide /> : <Money value={row.group.actual} />}
                  </TableCell>
                  <TableCell className="text-right tabular-nums">
                    {difference === null ? <NoGuide /> : <Difference cents={difference} />}
                  </TableCell>
                  <TableCell>
                    <DivergenceBadge status={row.group.status} />
                  </TableCell>
                  <TableCell>{row.group.cost_basis === "guide" ? "Guia" : "Estimativa"}</TableCell>
                </TableRow>
                {isOpen && row.components
                  ? row.components.map(([label, value]) => (
                      <TableRow key={`${row.key}-${label}`}>
                        <TableHead scope="row" className="pl-8 font-normal text-muted-foreground">
                          {label}
                        </TableHead>
                        <TableCell className="text-right">
                          <Money value={value} />
                        </TableCell>
                        <TableCell colSpan={4} />
                      </TableRow>
                    ))
                  : null}
                {isOpen && row.key === "fgts" && fgtsByEmployee ? (
                  <TableRow>
                    <TableCell colSpan={6} className="bg-muted/30">
                      <FgtsTable rows={fgtsByEmployee} />
                    </TableCell>
                  </TableRow>
                ) : null}
              </Fragment>
            );
          })}
        </TableBody>
      </ScrollTable>
      <p className="text-sm text-muted-foreground">{CHARGES_TEXTS.costNote}</p>
    </div>
  );
}

function Withholdings({
  month,
  security,
  thirteenth,
  wide,
}: {
  month: string;
  security: SocialSecurityData;
  thirteenth: boolean;
  wide: boolean;
}) {
  const title = CHARGES_TEXTS.withholdingsTitle(thirteenth);
  const headingId = thirteenth ? "withholdings-13" : "withholdings";
  const rows = [
    ["INSS descontado", security.employee_inss],
    ["IRRF retido", security.irrf],
  ] as const;
  if (!wide) {
    return (
      <section aria-labelledby={headingId} className="flex flex-col gap-2">
        <h2 id={headingId} className="text-lg font-semibold">
          {title}
        </h2>
        <ul className="flex flex-col gap-3">
          {rows.map(([label, value]) => (
            <li key={label} className="flex flex-col gap-1 surface p-3">
              <h3 className="flex items-center justify-between gap-2 font-medium">
                {label}
                {value.divergent ? <DivergenceBadge status="divergent" /> : null}
              </h3>
              <dl className="grid grid-cols-2 gap-x-4 gap-y-1 text-sm">
                <dt className="text-muted-foreground">Na folha</dt>
                <dd className="text-right">
                  <Money value={value.run} />
                </dd>
                <dt className="text-muted-foreground">Na guia</dt>
                <dd className="text-right">{value.guide === null ? <NoGuide /> : <Money value={value.guide} />}</dd>
              </dl>
            </li>
          ))}
        </ul>
        <p className="text-sm text-muted-foreground">{CHARGES_TEXTS.withholdingsNote}</p>
      </section>
    );
  }
  return (
    <section aria-labelledby={headingId} className="flex flex-col gap-2">
      <h2 id={headingId} className="text-lg font-semibold">
        {title}
      </h2>
      <ScrollTable label={CHARGES_TEXTS.withholdingsCaption(month, thirteenth)}>
        <TableCaption className="sr-only">{CHARGES_TEXTS.withholdingsCaption(month, thirteenth)}</TableCaption>
        <TableHeader>
          <TableRow>
            <TableHead scope="col">
              <span className="sr-only">Retenção</span>
            </TableHead>
            <TableHead scope="col" className="text-right">Na folha</TableHead>
            <TableHead scope="col" className="text-right">Na guia</TableHead>
            <TableHead scope="col">
              <span className="sr-only">Situação</span>
            </TableHead>
          </TableRow>
        </TableHeader>
        <TableBody>
          {rows.map(([label, value]) => (
            <TableRow key={label}>
              <TableHead scope="row">{label}</TableHead>
              <TableCell className="text-right">
                <Money value={value.run} />
              </TableCell>
              <TableCell className="text-right">{value.guide === null ? <NoGuide /> : <Money value={value.guide} />}</TableCell>
              <TableCell>{value.divergent ? <DivergenceBadge status="divergent" /> : null}</TableCell>
            </TableRow>
          ))}
        </TableBody>
      </ScrollTable>
      <p className="text-sm text-muted-foreground">{CHARGES_TEXTS.withholdingsNote}</p>
    </section>
  );
}

function Guides({
  guides,
  canSeeTitles,
  onEdit,
  onRemove,
}: {
  guides: readonly ChargeGuideData[];
  canSeeTitles: boolean;
  onEdit: ((entry: ChargeGuideData) => void) | null;
  onRemove: ((entry: ChargeGuideData) => void) | null;
}) {
  return (
    <section aria-labelledby="charges-guides" className="flex flex-col gap-3">
      <h2 id="charges-guides" className="text-lg font-semibold">
        {CHARGES_TEXTS.guidesTitle}
      </h2>
      <ul className="flex flex-col gap-3">
        {guides.map((entry) => {
          const name = guideName(entry.guide);
          return (
            <li key={entry.guide.id} className="flex flex-col gap-2 surface p-3">
              <span className="font-medium">{name}</span>
              <ul className="flex flex-col gap-1">
                {entry.titles.map((title) =>
                  title.removed_in_finance ? (
                    <li key={title.title_id} className="text-sm text-muted-foreground">
                      {CHARGES_TEXTS.removedInFinance}
                    </li>
                  ) : (
                    <li key={title.title_id} className="flex flex-wrap items-center gap-x-4 gap-y-1 text-sm">
                      <span>
                        Vencimento {title.due_on ? <DateTime value={title.due_on} format="date" /> : "—"}
                      </span>
                      <span>Valor {title.total === null ? "—" : <Money value={title.total} />}</span>
                      {canSeeTitles ? (
                        <Link
                          href={payableTitlePath(title.title_id)}
                          aria-label={CHARGES_TEXTS.seeTitleLabel(name)}
                          className="underline underline-offset-4"
                        >
                          {CHARGES_TEXTS.seeTitle}
                        </Link>
                      ) : null}
                    </li>
                  ),
                )}
              </ul>
              {entry.no_breakdown ? <p className="text-sm text-muted-foreground">{CHARGES_TEXTS.noBreakdown}</p> : null}
              {onEdit && onRemove ? (
                <div className="flex flex-wrap gap-2">
                  <Button
                    type="button"
                    variant="outline"
                    className="max-md:min-h-11"
                    aria-label={CHARGES_TEXTS.editGuideLabel(name)}
                    onClick={() => onEdit(entry)}
                  >
                    {CHARGES_TEXTS.editGuide}
                  </Button>
                  <Button
                    type="button"
                    variant="outline"
                    className="max-md:min-h-11"
                    aria-label={CHARGES_TEXTS.removeGuideLabel(name)}
                    onClick={() => onRemove(entry)}
                  >
                    {CHARGES_TEXTS.removeGuide}
                  </Button>
                </div>
              ) : null}
            </li>
          );
        })}
      </ul>
    </section>
  );
}

function HeaderLine({
  month,
  competence,
  profileMissing,
  profileValidFrom,
  canReadRuns,
}: {
  month: string;
  competence: string;
  profileMissing: boolean;
  profileValidFrom: string | null | undefined;
  canReadRuns: boolean;
}) {
  const runs = useRuns({ from: competence, to: competence, per_page: 100 }, { enabled: canReadRuns });
  const live = (runs.data?.data ?? []).filter((run) => !run.void);
  const profileText = `perfil do empregador${profileValidFrom ? ` de ${formatCompetence(profileValidFrom)}` : ""}`;
  const profileName = canReadRuns ? (
    <Link href={PAYROLL_SETTINGS_PATH} className="underline underline-offset-4">
      {profileText}
    </Link>
  ) : (
    profileText
  );
  const profile = profileMissing ? null : (
    <>
      {" e pelo "}
      {profileName}
    </>
  );
  if (canReadRuns && runs.data && live.length === 0) {
    if (profileMissing) return null;
    return <p className="text-sm text-muted-foreground">Estimativa pelo {profileName}.</p>;
  }
  if (!canReadRuns || live.length === 0) {
    return (
      <p className="text-sm text-muted-foreground">
        Estimativa pelas folhas de {month}
        {profile}.
      </p>
    );
  }
  if (live.length === 1) {
    const run = live[0];
    return (
      <p className="text-sm text-muted-foreground">
        Estimativa pela{" "}
        <Link href={runPath(run.id)} className="underline underline-offset-4">
          folha {RUN_TYPE_LABELS[run.run_type]} de {month}
        </Link>
        {profile}.
      </p>
    );
  }
  return (
    <div className="flex flex-col gap-1 text-sm text-muted-foreground">
      <p>
        Estimativa pelas {live.length} folhas de {month}
        {profile}.
      </p>
      <ul className="flex flex-wrap gap-x-3">
        {live.map((run) => (
          <li key={run.id}>
            <Link href={runPath(run.id)} className="underline underline-offset-4">
              {RUN_TYPE_LABELS[run.run_type]}
              {run.label ? ` · ${run.label}` : ""}
            </Link>
          </li>
        ))}
      </ul>
    </div>
  );
}

function ChargesContent() {
  const canRead = useCan(PAYROLL_READ);
  const canCreate = useCan(PAYROLL_CREATE);
  const canUpdate = useCan(PAYROLL_UPDATE);
  const canSeeTitles = useCan("title:read");
  const managesGuides = useCan(PAYROLL_GUIDE_MANAGE);
  const canRecordGuide = managesGuides || (canRead && canCreate && canSeeTitles);
  const canEditGuide = managesGuides || (canRead && canUpdate && canSeeTitles);
  const [saving, setSaving] = useState<GuideTarget | null>(null);
  const [removing, setRemoving] = useState<ChargeGuideData | null>(null);
  const remove = useRemoveGuide();
  const [param, setParam] = useQueryState("competencia", parseAsString);
  const month = isYearMonth(param) ? param : addMonths(currentMonthInBrasilia(), -1);
  const competence = competenceDate(month);
  const charges = useCharges(competence);
  const runs = useRuns({ from: competence, to: competence, per_page: 100 }, { enabled: canRead });
  const label = formatCompetence(competence);
  const wide = useMediaQuery("(min-width: 768px)", true);

  if (isApiError(charges.error) && charges.error.status === 403) return <ForbiddenState />;

  const header = (
    <div className="flex flex-col">
      <PageHeader
        title={CHARGES_TEXTS.title}
        actions={<CompetenceSelect value={month} onChange={(next) => void setParam(next)} />}
        className="pb-2"
      />
    </div>
  );

  if (charges.isPending) {
    return (
      <div className="flex flex-col gap-4">
        {header}
        <div className="flex flex-col gap-3" aria-busy="true">
          {Array.from({ length: 3 }, (_, index) => (
            <Skeleton key={index} className="h-10 w-full" />
          ))}
        </div>
      </div>
    );
  }

  if (charges.isError) {
    return (
      <div className="flex flex-col gap-4">
        {header}
        <ErrorAlert message={CHARGES_TEXTS.loadError} onRetry={() => void charges.refetch()} />
      </div>
    );
  }

  const data = charges.data;
  const groups = groupsOf(data);
  const divergent = groups.filter((row) => row.group.status === "divergent" && row.group.difference !== null);
  const noRun = canRead && runs.data !== undefined && runs.data.data.filter((run) => !run.void).length === 0;

  return (
    <div className="flex flex-col gap-6">
      <div className="flex flex-col gap-2">
        {header}
        <HeaderLine
          month={label}
          competence={competence}
          profileMissing={data.profile_missing}
          profileValidFrom={data.profile_valid_from}
          canReadRuns={canRead}
        />
      </div>
      {data.profile_missing ? (
        <Alert variant="warning" role="status">
          <TriangleAlert aria-hidden="true" />
          <AlertDescription className="flex flex-col items-start gap-2">
            <p>{CHARGES_TEXTS.profileMissing(label)}</p>
            {canRead ? (
              <Link href={PAYROLL_SETTINGS_PATH} className="underline underline-offset-4">
                {CHARGES_TEXTS.openProfile}
              </Link>
            ) : null}
          </AlertDescription>
        </Alert>
      ) : null}
      {noRun ? (
        <Alert variant="info">
          <Info aria-hidden="true" />
          <AlertDescription className="flex flex-col items-start gap-2">
            <p>{CHARGES_TEXTS.noRun(label)}</p>
            {canCreate ? (
              <Link href={newRunPath(month)} className="underline underline-offset-4">
                {CHARGES_TEXTS.recordRun}
              </Link>
            ) : null}
          </AlertDescription>
        </Alert>
      ) : null}
      {divergent.length > 0 ? (
        <Alert variant="warning" role="status">
          <TriangleAlert aria-hidden="true" />
          <AlertDescription>
            {divergent
              .map((row) =>
                CHARGES_TEXTS.divergent(row.label, formatMoney(Math.abs(row.group.difference ?? 0)), (row.group.difference ?? 0) > 0),
              )
              .join(" ")}
          </AlertDescription>
        </Alert>
      ) : null}
      {wide ? (
        <GroupsTable month={label} groups={groups} fgtsByEmployee={data.fgts_by_employee} />
      ) : (
        <GroupBlocks month={label} groups={groups} fgtsByEmployee={data.fgts_by_employee} />
      )}
      <Withholdings month={label} security={data.social_security} thirteenth={false} wide={wide} />
      {data.social_security_thirteenth ? (
        <Withholdings month={label} security={data.social_security_thirteenth} thirteenth wide={wide} />
      ) : null}
      {data.guides.length > 0 ? (
        <Guides
          guides={data.guides}
          canSeeTitles={canSeeTitles}
          onEdit={canEditGuide ? (entry) => setSaving({ competence, entry }) : null}
          onRemove={canEditGuide ? setRemoving : null}
        />
      ) : null}
      {canRecordGuide ? (
        <Button type="button" className="self-start max-md:min-h-11" onClick={() => setSaving({ competence, entry: null })}>
          {CHARGES_TEXTS.recordGuide}
        </Button>
      ) : null}
      <GuideDialog
        target={saving}
        name={saving?.entry ? guideName(saving.entry.guide) : ""}
        onOpenChange={(open) => {
          if (!open) setSaving(null);
        }}
        onRefresh={charges.refetch}
      />
      <ConfirmDialog
        open={removing !== null}
        onOpenChange={(open) => {
          if (!open) setRemoving(null);
        }}
        title={CHARGES_TEXTS.removeTitle(removing ? guideName(removing.guide) : "")}
        description={CHARGES_TEXTS.removeBody}
        confirmLabel={CHARGES_TEXTS.removeConfirm}
        pendingLabel="Removendo…"
        codes={["conflict", "not_found"]}
        onError={() => void charges.refetch()}
        onConfirm={async () => {
          if (!removing) return;
          await remove.mutateAsync({ id: removing.guide.id, version: removing.guide.version });
          notify.success(CHARGES_TEXTS.removed);
        }}
      />
    </div>
  );
}

export function ChargesPage() {
  const canOpen = useCanAny([PAYROLL_READ, PAYROLL_SUMMARY_READ, PAYROLL_GUIDE_MANAGE]);
  return canOpen ? <ChargesContent /> : <ForbiddenState />;
}
