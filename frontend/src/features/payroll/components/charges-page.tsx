"use client";

import { ChevronDown, Info, TriangleAlert } from "lucide-react";
import Link from "next/link";
import { parseAsString, useQueryState } from "nuqs";
import { Fragment, useState } from "react";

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

import { useCharges } from "../api/charges";
import { useRuns } from "../api/runs";
import type { ChargeGroupData, ChargeGuideData, EmployeeFgtsData, GuideKind, SocialSecurityData } from "../api/types";
import { competenceDate, formatCompetence } from "../lib/competence";
import { RUN_TYPE_LABELS } from "../lib/labels";
import { PAYROLL_SETTINGS_PATH, newRunPath, payableTitlePath, runPath } from "../lib/paths";
import { PAYROLL_CREATE, PAYROLL_READ, PAYROLL_SUMMARY_READ } from "../lib/permissions";
import { CompetenceSelect } from "./competence-select";
import { DivergenceBadge } from "./payroll-badges";

export const CHARGES_TEXTS = {
  title: "Encargos",
  fixedLine:
    "As guias (DARF e FGTS) serão registradas aqui numa próxima atualização. Por enquanto os encargos mostram o valor estimado pelo perfil do empregador.",
  profileMissing: (month: string) => `Não há perfil do empregador para ${month}. Sem ele os encargos não são estimados.`,
  openProfile: "Abrir perfil do empregador",
  noRun: (month: string) => `Não há folha registrada em ${month}. Registre a folha para estimar os encargos.`,
  recordRun: "Registrar folha",
  caption: (month: string) => `Encargos estimados e guias de ${month}`,
  withholdingsTitle: (thirteenth: boolean) => (thirteenth ? "Retenções dos funcionários do 13º" : "Retenções dos funcionários"),
  withholdingsCaption: (month: string) => `Retenções dos funcionários em ${month}`,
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
  loadError: "Não foi possível carregar os encargos.",
  fgtsCaption: "FGTS por funcionário",
  removedEmployee: "Funcionário removido",
  expand: (group: string) => `Mostrar detalhes de ${group}`,
};

const GUIDE_KIND_LABELS: Record<GuideKind, string> = {
  fgts_digital: "FGTS Digital",
  dctfweb_darf: "DARF DCTFWeb",
  darf_irrf: "DARF IRRF",
  other: "Outra guia",
};

function signed(cents: number): string {
  if (cents > 0) return `+${formatMoney(cents)}`;
  if (cents < 0) return `${MINUS_SIGN}${formatMoney(-cents)}`;
  return formatMoney(0);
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
              {row.employee_purged || !row.employee_name ? CHARGES_TEXTS.removedEmployee : row.employee_name}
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
      <div className="overflow-x-auto">
        <Table>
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
                      {difference === null ? (
                        <NoGuide />
                      ) : (
                        <span aria-label={`Diferença: ${formatMoney(Math.abs(difference))} ${difference >= 0 ? "a mais" : "a menos"}`}>
                          {signed(difference)}
                        </span>
                      )}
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
        </Table>
      </div>
      <p className="text-sm text-muted-foreground">{CHARGES_TEXTS.costNote}</p>
    </div>
  );
}

function Withholdings({ month, security, thirteenth }: { month: string; security: SocialSecurityData; thirteenth: boolean }) {
  const title = CHARGES_TEXTS.withholdingsTitle(thirteenth);
  const headingId = thirteenth ? "withholdings-13" : "withholdings";
  return (
    <section aria-labelledby={headingId} className="flex flex-col gap-2">
      <h2 id={headingId} className="text-lg font-semibold">
        {title}
      </h2>
      <Table>
        <TableCaption className="sr-only">{CHARGES_TEXTS.withholdingsCaption(month)}</TableCaption>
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
          {(
            [
              ["INSS descontado", security.employee_inss],
              ["IRRF retido", security.irrf],
            ] as const
          ).map(([label, value]) => (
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
      </Table>
      <p className="text-sm text-muted-foreground">{CHARGES_TEXTS.withholdingsNote}</p>
    </section>
  );
}

function Guides({ guides, canSeeTitles }: { guides: readonly ChargeGuideData[]; canSeeTitles: boolean }) {
  return (
    <section aria-labelledby="charges-guides" className="flex flex-col gap-3">
      <h2 id="charges-guides" className="text-lg font-semibold">
        {CHARGES_TEXTS.guidesTitle}
      </h2>
      <ul className="flex flex-col gap-3">
        {guides.map((entry) => {
          const name = guideName(entry.guide);
          return (
            <li key={entry.guide.id} className="flex flex-col gap-2 rounded-lg border p-3">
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
  const profile = profileMissing ? null : (
    <>
      {" e pelo "}
      <Link href={PAYROLL_SETTINGS_PATH} className="underline underline-offset-4">
        perfil do empregador{profileValidFrom ? ` de ${formatCompetence(profileValidFrom)}` : ""}
      </Link>
    </>
  );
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
  const canSeeTitles = useCan("title:read");
  const [param, setParam] = useQueryState("competencia", parseAsString);
  const month = isYearMonth(param) ? param : addMonths(currentMonthInBrasilia(), -1);
  const competence = competenceDate(month);
  const charges = useCharges(competence);
  const runs = useRuns({ from: competence, to: competence, per_page: 100 }, { enabled: canRead });
  const label = formatCompetence(competence);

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
            <Link href={PAYROLL_SETTINGS_PATH} className="underline underline-offset-4">
              {CHARGES_TEXTS.openProfile}
            </Link>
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
      <Alert variant="info">
        <Info aria-hidden="true" />
        <AlertDescription>{CHARGES_TEXTS.fixedLine}</AlertDescription>
      </Alert>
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
      <GroupsTable month={label} groups={groups} fgtsByEmployee={data.fgts_by_employee} />
      <Withholdings month={label} security={data.social_security} thirteenth={false} />
      {data.social_security_thirteenth ? (
        <Withholdings month={label} security={data.social_security_thirteenth} thirteenth />
      ) : null}
      {data.guides.length > 0 ? <Guides guides={data.guides} canSeeTitles={canSeeTitles} /> : null}
    </div>
  );
}

export function ChargesPage() {
  const canOpen = useCanAny([PAYROLL_READ, PAYROLL_SUMMARY_READ]);
  return canOpen ? <ChargesContent /> : <ForbiddenState />;
}
