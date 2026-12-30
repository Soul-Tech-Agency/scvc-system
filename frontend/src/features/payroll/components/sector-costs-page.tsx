"use client";

import { Info, Split } from "lucide-react";
import Link from "next/link";
import { parseAsString, useQueryState } from "nuqs";

import { EmptyState } from "@/components/shared/empty-state";
import { ErrorState } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { Money } from "@/components/shared/formatted-values";
import { LoadingState } from "@/components/shared/loading-state";
import { PageHeader } from "@/components/shared/page-header";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { TableBody, TableCaption, TableCell, TableFooter, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { useCan } from "@/lib/account/active-company-context";
import { isApiError } from "@/lib/api/api-error";
import { addMonths, currentMonthInBrasilia, isYearMonth } from "@/lib/month";
import { cn } from "@/lib/utils";

import { useSectorCosts, type SectorCost } from "../api/cost-centers";
import { competenceDate, formatCompetence } from "../lib/competence";
import { COST_CENTER_KIND_LABELS } from "../lib/labels";
import { PAYROLL_SECTORS_PATH } from "../lib/paths";
import { PAYROLL_READ, PAYROLL_SUMMARY_READ } from "../lib/permissions";
import { CompetenceSelect } from "./competence-select";
import { ScrollTable } from "./scroll-table";

export const SECTOR_COSTS_TEXTS = {
  title: "Custo por setor",
  intro: "O que a empresa gasta com pessoal em cada setor: salários, encargos e a parte do mês de férias e 13º.",
  caption: (month: string) => `Custo de pessoal por setor em ${month}`,
  hiddenAmount: "Uma pessoa só",
  hidden: (count: number) =>
    count === 1
      ? "Um setor tem uma pessoa só: o valor não aparece, porque seria o salário dela, e fica fora do total."
      : `${count} setores têm uma pessoa só: os valores não aparecem, porque seriam o salário dela, e ficam fora do total.`,
  onePerson: "É o custo de uma pessoa só.",
  pending: "Inclui o custo de quem está sem setor e sem rateio.",
  estimated: "Parte dos encargos é estimada: ainda falta guia deste mês.",
  total: "Total",
  shownTotal: "Total dos setores mostrados",
  emptyTitle: (month: string) => `Nenhum custo de pessoal em ${month}`,
  emptyDescription: "O custo vem da folha do mês. Escolha um mês com folha registrada.",
  sectors: "Ver os setores",
};

function Notes({ sector, pay }: { sector: SectorCost; pay: boolean }) {
  const notes = [
    pay && sector.single_person ? SECTOR_COSTS_TEXTS.onePerson : null,
    sector.pending ? SECTOR_COSTS_TEXTS.pending : null,
  ].filter((note) => note !== null);
  return notes.length ? <span className="block text-sm text-muted-foreground">{notes.join(" ")}</span> : null;
}

function SectorCostsView() {
  const pay = useCan(PAYROLL_READ);
  const [chosen, setChosen] = useQueryState("competencia", parseAsString);
  const competence = isYearMonth(chosen) ? chosen : addMonths(currentMonthInBrasilia(), -1);
  const costs = useSectorCosts(competenceDate(competence));
  if (isApiError(costs.error) && costs.error.status === 403) return <ForbiddenState />;
  const month = formatCompetence(competenceDate(competence));

  return (
    <div className="flex flex-col">
      <PageHeader
        title={SECTOR_COSTS_TEXTS.title}
        actions={<CompetenceSelect value={competence} onChange={(next) => void setChosen(next)} />}
      />
      <p className="mb-4 text-sm text-muted-foreground">
        {SECTOR_COSTS_TEXTS.intro}{" "}
        {pay ? (
          <Link href={PAYROLL_SECTORS_PATH} className="text-foreground underline underline-offset-4">
            {SECTOR_COSTS_TEXTS.sectors}
          </Link>
        ) : null}
      </p>
      {costs.isPending ? (
        <LoadingState rows={5} mobileRows={5} />
      ) : costs.isError ? (
        <ErrorState onRetry={() => void costs.refetch()} />
      ) : costs.data.data.length === 0 ? (
        <EmptyState icon={Split} title={SECTOR_COSTS_TEXTS.emptyTitle(month)} description={SECTOR_COSTS_TEXTS.emptyDescription} />
      ) : (
        <div
          className={cn("flex flex-col gap-4", costs.isPlaceholderData && "opacity-60")}
          aria-busy={costs.isPlaceholderData || undefined}
        >
          {costs.data.meta.hidden > 0 ? (
            <Alert variant="info" role="status">
              <Info aria-hidden="true" />
              <AlertDescription>{SECTOR_COSTS_TEXTS.hidden(costs.data.meta.hidden)}</AlertDescription>
            </Alert>
          ) : null}
          <ScrollTable label={SECTOR_COSTS_TEXTS.caption(month)}>
            <TableCaption className="sr-only">{SECTOR_COSTS_TEXTS.caption(month)}</TableCaption>
            <TableHeader>
              <TableRow>
                <TableHead scope="col">Setor</TableHead>
                <TableHead scope="col">Tipo</TableHead>
                <TableHead scope="col" className="text-right">
                  Custo
                </TableHead>
              </TableRow>
            </TableHeader>
            <TableBody>
              {costs.data.data.map((sector) => (
                <TableRow key={sector.cost_center_id}>
                  <TableCell className="whitespace-normal wrap-anywhere">
                    {sector.name}
                    {sector.removed ? <span className="text-muted-foreground"> (removido)</span> : null}
                    <Notes sector={sector} pay={pay} />
                  </TableCell>
                  <TableCell>{COST_CENTER_KIND_LABELS[sector.kind]}</TableCell>
                  <TableCell className="text-right">
                    {sector.amount === null ? (
                      <span className="text-muted-foreground">{SECTOR_COSTS_TEXTS.hiddenAmount}</span>
                    ) : (
                      <Money value={sector.amount} />
                    )}
                  </TableCell>
                </TableRow>
              ))}
            </TableBody>
            <TableFooter>
              <TableRow>
                <TableHead scope="row" colSpan={2}>
                  {costs.data.meta.hidden > 0 ? SECTOR_COSTS_TEXTS.shownTotal : SECTOR_COSTS_TEXTS.total}
                </TableHead>
                <TableCell className="text-right">
                  <Money value={costs.data.meta.total} />
                </TableCell>
              </TableRow>
            </TableFooter>
          </ScrollTable>
          {costs.data.meta.estimated ? (
            <p className="text-sm text-muted-foreground">{SECTOR_COSTS_TEXTS.estimated}</p>
          ) : null}
        </div>
      )}
    </div>
  );
}

export function SectorCostsPage() {
  const pay = useCan(PAYROLL_READ);
  const totals = useCan(PAYROLL_SUMMARY_READ);
  return pay || totals ? <SectorCostsView /> : <ForbiddenState />;
}
