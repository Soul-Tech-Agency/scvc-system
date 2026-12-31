"use client";

import { FileText, Info, TriangleAlert } from "lucide-react";
import Link from "next/link";
import { parseAsInteger, parseAsString, parseAsStringLiteral, useQueryStates } from "nuqs";
import { useState } from "react";

import { ActionsMenu, type MenuEntry } from "@/components/shared/actions-menu";
import { DownloadButton } from "@/components/shared/download-button";
import { ErrorAlert } from "@/components/shared/error-state";
import { DateTime, FileSize, Money } from "@/components/shared/formatted-values";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { NotFoundState } from "@/components/shared/not-found-state";
import { PageHeader } from "@/components/shared/page-header";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import { TableBody, TableCaption, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { useCan } from "@/lib/account/active-company-context";
import { isApiError } from "@/lib/api/api-error";
import { formatDate, formatMoney, MINUS_SIGN } from "@/lib/formatters";

import { useMemberNameMap } from "../api/member-names";
import { useRubrics } from "../api/rubrics";
import { fetchRunDocument, useRun } from "../api/runs";
import type { RunData, TotalsData } from "../api/types";
import { formatCompetence, monthOf } from "../lib/competence";
import { PAYROLL_PATH, chargesPath, correctRunPath, reconciliationPath } from "../lib/paths";
import { PAYROLL_CREATE, PAYROLL_READ } from "../lib/permissions";
import { RunTypeBadge, ReversedBadge, SourceBadge, TotalsBadge, VersionBadge } from "./payroll-badges";
import { ReverseRunDialog, type ReverseTarget } from "./reverse-run-dialog";
import { RunPdfUpload } from "./run-pdf-upload";
import { RunEmployeesTab } from "./run-employees-tab";
import { MemberName, RunRubricsTab, RunVersionsTab } from "./run-tabs-extra";
import { ScrollTable } from "./scroll-table";

export const RUN_TEXTS = {
  back: "Folhas",
  title: (month: string) => `Folha de ${month}`,
  recordedAt: "Registrada em",
  by: "por",
  reason: (text: string) => `Motivo: ${text}`,
  correct: "Corrigir (nova versão)",
  menu: (month: string) => `Ações da folha de ${month}`,
  reverse: "Estornar folha",
  charges: "Ver encargos",
  reconciliation: "Ver conciliação",
  reversed: (date: string) => `Esta folha foi estornada em ${date}. Ela não entra mais nos relatórios; o registro continua aqui.`,
  older: (number: number, current: number) =>
    `Você está vendo a versão ${number}, que foi substituída pela versão ${current}. Os relatórios usam a versão ${current}.`,
  seeCurrent: "Ver versão atual",
  pdfTitle: "PDF do contador",
  noPdf: "Nenhum PDF do contador anexado.",
  downloadPdf: "Baixar PDF",
  totalsTitle: "Totais",
  totalsCaption: "Totais calculados e do contador",
  differs: (rows: string) => `Os totais calculados não batem com os do contador: ${rows}.`,
  differenceOf: (label: string, value: string) => `${label.toLowerCase()}, diferença de ${value}`,
  basesTitle: "Bases do contador",
  tabs: { funcionarios: "Funcionários", rubricas: "Rubricas", versoes: "Versões" },
  loadError: "Não foi possível carregar a folha.",
  listName: "Voltar para folhas",
};

const TABS = ["funcionarios", "rubricas", "versoes"] as const;
const ROWS = [
  ["Proventos", "earnings"],
  ["Descontos", "deductions"],
  ["Líquido", "net"],
] as const;

function signedMoney(cents: number): string {
  return cents < 0 ? `${MINUS_SIGN}${formatMoney(-cents)}` : formatMoney(cents);
}

function Totals({ run }: { run: RunData }) {
  const reported: TotalsData | null = run.void ? null : run.reported;
  const differing = reported
    ? ROWS.filter(([, key]) => run.totals[key] !== reported[key]).map(([label, key]) =>
        RUN_TEXTS.differenceOf(label, formatMoney(Math.abs(run.totals[key] - reported[key]))),
      )
    : [];
  return (
    <section aria-labelledby="run-totals" className="flex flex-col gap-3">
      <h2 id="run-totals" className="text-lg font-semibold">
        {RUN_TEXTS.totalsTitle}
      </h2>
      {differing.length > 0 ? (
        <Alert variant="warning" role="status">
          <TriangleAlert aria-hidden="true" />
          <AlertDescription>{RUN_TEXTS.differs(differing.join("; "))}</AlertDescription>
        </Alert>
      ) : null}
      <ScrollTable label={RUN_TEXTS.totalsCaption}>
        <TableCaption className="sr-only">{RUN_TEXTS.totalsCaption}</TableCaption>
        <TableHeader>
          <TableRow>
            <TableHead scope="col">
              <span className="sr-only">Total</span>
            </TableHead>
            <TableHead scope="col" className="text-right">Calculado</TableHead>
            <TableHead scope="col" className="text-right">Contador</TableHead>
            <TableHead scope="col" className="text-right">Diferença</TableHead>
            <TableHead scope="col">Situação</TableHead>
          </TableRow>
        </TableHeader>
        <TableBody>
          {ROWS.map(([label, key]) => {
            const difference = reported ? run.totals[key] - reported[key] : null;
            return (
              <TableRow key={key}>
                <TableHead scope="row">{label}</TableHead>
                <TableCell className="text-right">
                  <Money value={run.totals[key]} />
                </TableCell>
                <TableCell className="text-right">{reported ? <Money value={reported[key]} /> : "—"}</TableCell>
                <TableCell className={difference !== null && difference < 0 ? "text-right text-destructive tabular-nums" : "text-right tabular-nums"}>
                  {difference === null ? "—" : signedMoney(difference)}
                </TableCell>
                <TableCell>{reported ? <TotalsBadge status={difference === 0 ? "matches" : "differs"} /> : null}</TableCell>
              </TableRow>
            );
          })}
        </TableBody>
      </ScrollTable>
    </section>
  );
}

function Bases({ run }: { run: RunData }) {
  const sum = (pick: (employee: RunData["employees"][number]) => number) =>
    run.employees.reduce((total, employee) => total + pick(employee), 0);
  return (
    <section aria-labelledby="run-bases" className="flex flex-col gap-2">
      <h2 id="run-bases" className="text-lg font-semibold">
        {RUN_TEXTS.basesTitle}
      </h2>
      <dl className="grid grid-cols-2 gap-3 md:grid-cols-4">
        {(
          [
            ["Base INSS", sum((employee) => employee.inss_base)],
            ["Base FGTS", sum((employee) => employee.fgts_base)],
            ["FGTS", sum((employee) => employee.fgts_amount)],
            ["Base IRRF", sum((employee) => employee.irrf_base)],
          ] as const
        ).map(([label, value]) => (
          <div key={label} className="flex flex-col">
            <dt className="text-sm text-muted-foreground">{label}</dt>
            <dd className="tabular-nums">
              <Money value={value} />
            </dd>
          </div>
        ))}
      </dl>
    </section>
  );
}

function RunSkeleton() {
  return (
    <div className="flex flex-col gap-4" aria-busy="true">
      <Skeleton className="h-8 w-64" />
      <Skeleton className="h-28 w-full" />
      {Array.from({ length: 6 }, (_, index) => (
        <Skeleton key={index} className="h-10 w-full" />
      ))}
    </div>
  );
}

function RunDetail({ id }: { id: string }) {
  const canCreate = useCan(PAYROLL_CREATE);
  const [params, setParams] = useQueryStates({
    aba: parseAsStringLiteral(TABS).withDefault("funcionarios"),
    versao: parseAsInteger,
    funcionario: parseAsString,
  });
  const run = useRun(id, params.versao);
  const rubrics = useRubrics();
  const memberName = useMemberNameMap();
  const [reversing, setReversing] = useState<ReverseTarget | null>(null);

  if (run.isLoadingError && isApiError(run.error) && run.error.status === 403) return <ForbiddenState />;
  if (run.isLoadingError && isApiError(run.error) && run.error.status === 404) {
    return <NotFoundState listName={RUN_TEXTS.listName} listHref={PAYROLL_PATH} />;
  }

  const back = (
    <Link href={PAYROLL_PATH} className="mb-2 text-sm text-muted-foreground underline-offset-4 hover:underline">
      {RUN_TEXTS.back}
    </Link>
  );

  if (run.isLoadingError) {
    return (
      <div className="flex flex-col">
        {back}
        <ErrorAlert message={RUN_TEXTS.loadError} onRetry={() => void run.refetch()} />
      </div>
    );
  }
  if (run.isPending) {
    return (
      <div className="flex flex-col">
        {back}
        <RunSkeleton />
      </div>
    );
  }

  const { data: detail, versions, documents } = run.data;
  const month = formatCompetence(detail.competence);
  const isCurrent = detail.number === detail.current_number;
  const editable = canCreate && isCurrent && !detail.void;
  const catalog = new Map((rubrics.data ?? []).map((rubric) => [rubric.id, rubric]));
  const pdf = documents.find((document) => !document.purged && document.media_type === "application/pdf") ?? null;
  const entries: MenuEntry[] = [
    { kind: "link", label: RUN_TEXTS.charges, href: chargesPath(monthOf(detail.competence)) },
    ...(detail.run_type === "monthly" && !detail.void
      ? [{ kind: "link" as const, label: RUN_TEXTS.reconciliation, href: reconciliationPath(monthOf(detail.competence)) }]
      : []),
    ...(editable
      ? [
          {
            kind: "destructive" as const,
            label: RUN_TEXTS.reverse,
            onSelect: () => setReversing({ id: detail.id, competence: detail.competence, baseNumber: detail.current_number }),
          },
        ]
      : []),
  ];

  return (
    <div className="flex flex-col gap-6">
      <div className="flex flex-col">
        {back}
        <PageHeader
          title={RUN_TEXTS.title(month)}
          badges={
            <>
              <RunTypeBadge runType={detail.run_type} />
              <SourceBadge source={detail.source} />
              <VersionBadge number={detail.number} current={isCurrent} />
              {detail.void ? <ReversedBadge /> : null}
            </>
          }
          description={
            <span className="flex flex-col gap-1">
              <span>
                {RUN_TEXTS.recordedAt} <DateTime value={detail.created_at} />
                {memberName(detail.created_by) === undefined ? null : (
                  <>
                    {" "}
                    {RUN_TEXTS.by} <MemberName name={memberName(detail.created_by)} />
                  </>
                )}
              </span>
              {detail.reason ? <span className="wrap-anywhere">{RUN_TEXTS.reason(detail.reason)}</span> : null}
            </span>
          }
          primaryAction={
            editable ? (
              <Button asChild className="max-sm:w-full">
                <Link href={correctRunPath(detail.id)}>{RUN_TEXTS.correct}</Link>
              </Button>
            ) : null
          }
          actions={<ActionsMenu label={RUN_TEXTS.menu(month)} entries={entries} />}
          actionsBesideTitle
          className="pb-0"
        />
      </div>
      {detail.void && isCurrent ? (
        <Alert variant="info">
          <Info aria-hidden="true" />
          <AlertDescription>
            {RUN_TEXTS.reversed(formatDate(detail.created_at))}
          </AlertDescription>
        </Alert>
      ) : null}
      {!isCurrent ? (
        <Alert variant="info">
          <Info aria-hidden="true" />
          <AlertDescription className="flex flex-col items-start gap-3">
            <p>{RUN_TEXTS.older(detail.number, detail.current_number)}</p>
            <Button type="button" variant="outline" className="text-foreground" onClick={() => void setParams({ versao: null })}>
              {RUN_TEXTS.seeCurrent}
            </Button>
          </AlertDescription>
        </Alert>
      ) : null}
      <section aria-labelledby="run-pdf" className="flex flex-col gap-2">
        <h2 id="run-pdf" className="text-lg font-semibold">
          {RUN_TEXTS.pdfTitle}
        </h2>
        {pdf ? (
          <div className="flex flex-wrap items-center gap-3">
            <FileText aria-hidden="true" className="size-5 text-muted-foreground" />
            <FileSize bytes={pdf.size_bytes} />
            <DownloadButton fetchFile={() => fetchRunDocument(pdf.document_id)}>
              {RUN_TEXTS.downloadPdf}
            </DownloadButton>
          </div>
        ) : (
          <>
            <p className="text-sm text-muted-foreground">{RUN_TEXTS.noPdf}</p>
            {canCreate && isCurrent ? <RunPdfUpload runId={detail.id} onAttached={() => run.refetch()} /> : null}
          </>
        )}
      </section>
      <Totals run={detail} />
      <Bases run={detail} />
      <Tabs value={params.aba} onValueChange={(value) => void setParams({ aba: value as (typeof TABS)[number] })}>
        <TabsList>
          {TABS.map((tab) => (
            <TabsTrigger key={tab} value={tab} className="max-md:h-11">
              {RUN_TEXTS.tabs[tab]}
            </TabsTrigger>
          ))}
        </TabsList>
        <TabsContent value="funcionarios">
          <RunEmployeesTab
            month={month}
            employees={detail.employees}
            rubrics={catalog}
            openId={params.funcionario}
            onOpen={(employeeId) => void setParams({ funcionario: employeeId })}
          />
        </TabsContent>
        <TabsContent value="rubricas">
          <RunRubricsTab employees={detail.employees} rubrics={catalog} />
        </TabsContent>
        <TabsContent value="versoes">
          <RunVersionsTab
            runId={detail.id}
            versions={versions}
            current={detail.current_number}
            memberName={memberName}
            onView={(number) => void setParams({ versao: number === detail.current_number ? null : number, aba: "funcionarios" })}
          />
        </TabsContent>
      </Tabs>
      <ReverseRunDialog
        target={reversing}
        onOpenChange={(open) => {
          if (!open) setReversing(null);
        }}
        onRefresh={() => run.refetch()}
      />
    </div>
  );
}

export function RunPage({ id }: { id: string }) {
  const canRead = useCan(PAYROLL_READ);
  return canRead ? <RunDetail id={id} /> : <ForbiddenState />;
}
