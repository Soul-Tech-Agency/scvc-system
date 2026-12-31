"use client";

import { useQuery } from "@tanstack/react-query";
import { LandPlot, Sprout } from "lucide-react";
import Link from "next/link";
import { parseAsString, parseAsStringLiteral, useQueryStates } from "nuqs";
import { useState } from "react";

import { ActionsMenu, type MenuEntry } from "@/components/shared/actions-menu";
import { EmptyState } from "@/components/shared/empty-state";
import { ErrorAlert } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { Area, EmptyValue, Money, SACA_TITLE } from "@/components/shared/formatted-values";
import { HARVEST_PAGE_SIZE, HarvestSelect } from "@/components/shared/harvest-select";
import { PageHeader } from "@/components/shared/page-header";
import { pickHarvestInProgress } from "@/components/shared/planting-picker";
import { TextLink } from "@/components/shared/text-link";
import { Button } from "@/components/ui/button";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Skeleton } from "@/components/ui/skeleton";
import { Table, TableBody, TableCell, TableFooter, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { useCan, useCanAll } from "@/lib/account/active-company-context";
import { errorMessage, isApiError } from "@/lib/api/api-error";
import { todayInBrasilia } from "@/lib/period";
import { useDefaultHarvest } from "@/lib/harvest-filter";
import { REGISTER_APPLICATION } from "@/lib/permissions";
import { harvestListQueryOptions, harvestText, type Harvest } from "@/lib/records/harvests";
import { plantingQueryOptions } from "@/lib/records/plantings";
import { formatHundredths, type AreaUnit } from "@/lib/units";
import { useMediaQuery } from "@/lib/use-media-query";

import { fieldQueryOptions } from "../api/fields";
import {
  useHarvestComparison,
  type HarvestComparison,
  type HarvestComparisonRow,
  type PlantingFigures,
} from "../api/harvest-comparison";
import { newApplicationPath, newHarvestRecordPath, plantingPath } from "../lib/paths";
import { PlantingDialog } from "@/components/shared/planting-dialog";

export const HARVEST_COMPARISON_TEXTS = {
  title: "Comparação da safra",
  description: "Quanto cada talhão custou e produziu na safra.",
  addPlanting: "Adicionar plantio",
  note: "O custo é o que o talhão gastou na safra: os produtos das aplicações lançadas no estoque e as despesas ligadas a ele, pagas ou não, menos os descontos e o que o fornecedor não cobrou. A produtividade e o custo por saca usam o peso final, depois dos descontos.",
  totalNote:
    "A produtividade do total conta a área de todos os talhões da safra, inclusive os que ainda não têm colheita.",
  noHarvestTitle: "Nenhuma safra cadastrada",
  noHarvestText: "A comparação é feita por safra. Cadastre a safra e depois adicione o plantio de cada talhão.",
  createHarvest: "Cadastrar safra",
  noPlantingTitle: "Nenhum talhão nesta safra",
  noPlantingText: "Adicione o plantio de cada talhão nesta safra para ver o que cada um custou e produziu.",
  total: "Total da safra",
  outside: "Fora dos talhões",
  outsideNote:
    "Destes valores, só os produtos aplicados entram no custo dos talhões. As despesas gerais são as contas a pagar e as saídas sem talhão, com data dentro da safra. Outra safra no mesmo período mostra as mesmas despesas. Uma entrada no estoque com custo e a conta dela digitada à parte contam nas duas linhas.",
  applicationsTotal: "Produtos aplicados nos talhões",
  usedOutsideFields: "Usado na safra, fora dos talhões",
  generalExpenses: "Despesas gerais do período",
  interest: "Juros e multas das contas dos talhões",
  payrollHidden: "Sem os gastos com pessoal: você não tem permissão para ver.",
  withoutProperty: "Sem propriedade",
  noRecord: "sem colheita",
  seeCosts: "Ver custos e aplicações",
  registerApplication: "Registrar aplicação",
  registerHarvest: "Registrar colheita",
  editPlanting: "Editar plantio",
  retry: "Tentar de novo",
};

const UNITS = ["alq-paulista", "ha", "alq-mineiro"] as const;
type UnitKey = (typeof UNITS)[number];

type UnitInfo = {
  area: AreaUnit;
  label: string;
  name: string;
  announce: string;
  cost: "cost_per_alqueire_paulista" | "cost_per_hectare" | "cost_per_alqueire_mineiro";
  sacks: "sacks_per_alqueire_paulista" | "sacks_per_hectare" | "sacks_per_alqueire_mineiro";
};

const UNIT_INFO: Record<UnitKey, UnitInfo> = {
  "alq-paulista": {
    area: "alqueire_paulista",
    label: "Alqueire paulista",
    name: "alq. paulista",
    announce: "alqueires paulistas",
    cost: "cost_per_alqueire_paulista",
    sacks: "sacks_per_alqueire_paulista",
  },
  ha: {
    area: "hectare",
    label: "Hectare",
    name: "ha",
    announce: "hectares",
    cost: "cost_per_hectare",
    sacks: "sacks_per_hectare",
  },
  "alq-mineiro": {
    area: "alqueire_mineiro",
    label: "Alqueire mineiro",
    name: "alq. mineiro",
    announce: "alqueires mineiros",
    cost: "cost_per_alqueire_mineiro",
    sacks: "sacks_per_alqueire_mineiro",
  },
};

const comparisonFilters = { safra: parseAsString, unidade: parseAsStringLiteral(UNITS) };

function NoRecord() {
  return <EmptyValue hiddenText={HARVEST_COMPARISON_TEXTS.noRecord} />;
}

function Sacks({ hundredths, abbr = false }: { hundredths: number | null; abbr?: boolean }) {
  if (hundredths === null) return <NoRecord />;
  return (
    <span className="tabular-nums">
      {`${formatHundredths(hundredths)} `}
      {abbr ? <abbr title={SACA_TITLE}>sc</abbr> : "sc"}
    </span>
  );
}

function SacksPer({ hundredths, unit }: { hundredths: number | null; unit: UnitInfo }) {
  if (hundredths === null) return <NoRecord />;
  return <span className="tabular-nums">{`${formatHundredths(hundredths)} sc/${unit.name}`}</span>;
}

function CostPerSack({ cents }: { cents: number | null }) {
  if (cents === null) return <NoRecord />;
  return <Money value={cents} />;
}

function OutsideFields({ comparison }: { comparison: HarvestComparison }) {
  return (
    <section aria-labelledby="fora-dos-talhoes" className="mt-6 flex flex-col gap-3">
      <h2 id="fora-dos-talhoes" className="text-lg font-semibold">
        {HARVEST_COMPARISON_TEXTS.outside}
      </h2>
      <dl className="grid grid-cols-1 gap-3 surface p-3 md:grid-cols-2 lg:grid-cols-4">
        <Pair label={HARVEST_COMPARISON_TEXTS.applicationsTotal}>
          <Money value={comparison.applications_total} />
        </Pair>
        <Pair label={HARVEST_COMPARISON_TEXTS.usedOutsideFields}>
          <Money value={comparison.used_outside_fields} />
        </Pair>
        <Pair label={HARVEST_COMPARISON_TEXTS.generalExpenses}>
          <Money value={comparison.general_expenses} />
        </Pair>
        <Pair label={HARVEST_COMPARISON_TEXTS.interest}>
          <Money value={comparison.interest_total} />
        </Pair>
      </dl>
      <p className="text-sm text-muted-foreground">{HARVEST_COMPARISON_TEXTS.outsideNote}</p>
    </section>
  );
}

function useRowActions(onEdit: (row: HarvestComparisonRow) => void) {
  const canApply = useCanAll(REGISTER_APPLICATION);
  const canHarvest = useCan("field_harvest:create");
  const canUpdate = useCan("field:update");
  return (row: HarvestComparisonRow): MenuEntry[] => [
    { kind: "link", label: HARVEST_COMPARISON_TEXTS.seeCosts, href: plantingPath(row.planting_id) },
    ...(canApply
      ? [{ kind: "link" as const, label: HARVEST_COMPARISON_TEXTS.registerApplication, href: newApplicationPath(row.planting_id) }]
      : []),
    ...(canHarvest
      ? [{ kind: "link" as const, label: HARVEST_COMPARISON_TEXTS.registerHarvest, href: newHarvestRecordPath(row.planting_id) }]
      : []),
    ...(canUpdate
      ? [{ kind: "action" as const, label: HARVEST_COMPARISON_TEXTS.editPlanting, onSelect: () => onEdit(row) }]
      : []),
  ];
}

function rowName(row: HarvestComparisonRow): string {
  return row.field_name ?? "Talhão removido";
}

function Pair({ label, children }: { label: string; children: React.ReactNode }) {
  return (
    <div className="flex flex-col">
      <dt className="text-sm text-muted-foreground">{label}</dt>
      <dd className="tabular-nums">{children}</dd>
    </div>
  );
}

function FiguresPairs({ figures, unit }: { figures: PlantingFigures; unit: UnitInfo }) {
  return (
    <dl className="grid grid-cols-1 gap-3 min-[400px]:grid-cols-2">
      <Pair label="Área plantada">
        <Area m2={figures.planted_area_m2} variant="value" unit={unit.area} />
      </Pair>
      <Pair label="Custo">
        <Money value={figures.total} />
      </Pair>
      <Pair label={`Custo por ${unit.name}`}>
        <Money value={figures[unit.cost]} />
      </Pair>
      <Pair label="Colhido">
        <Sacks hundredths={figures.sacks} />
      </Pair>
      <Pair label={`Sacas por ${unit.name}`}>
        <SacksPer hundredths={figures[unit.sacks]} unit={unit} />
      </Pair>
      <Pair label="Custo por saca">
        <CostPerSack cents={figures.cost_per_sack} />
      </Pair>
    </dl>
  );
}

function ComparisonTable({
  rows,
  totals,
  unit,
  caption,
  actionsFor,
}: {
  rows: HarvestComparisonRow[];
  totals: PlantingFigures;
  unit: UnitInfo;
  caption: string;
  actionsFor: (row: HarvestComparisonRow) => MenuEntry[];
}) {
  const head = "bg-muted px-3";
  return (
    <div className="overflow-x-auto surface">
      <Table>
        <caption className="sr-only">{caption}</caption>
        <TableHeader>
          <TableRow className="hover:bg-transparent">
            <TableHead scope="col" className={`${head} max-lg:sticky max-lg:left-0`}>
              Talhão
            </TableHead>
            <TableHead scope="col" className={`${head} text-right max-lg:hidden`}>
              Área plantada
            </TableHead>
            <TableHead scope="col" className={`${head} text-right`}>
              Custo
            </TableHead>
            <TableHead scope="col" className={`${head} text-right`}>
              {`Custo por ${unit.name}`}
            </TableHead>
            <TableHead scope="col" className={`${head} text-right`}>
              Colhido
            </TableHead>
            <TableHead scope="col" className={`${head} text-right`}>
              {`Sacas por ${unit.name}`}
            </TableHead>
            <TableHead scope="col" className={`${head} text-right`}>
              Custo por saca
            </TableHead>
            <TableHead scope="col" className={`${head} text-right`}>
              <span className="sr-only">Ações</span>
            </TableHead>
          </TableRow>
        </TableHeader>
        <TableBody>
          {rows.map((row, index) => (
            <TableRow key={row.planting_id} className="hover:bg-transparent">
              <TableCell className="px-3 whitespace-normal wrap-anywhere">
                <span className="flex flex-col">
                  <TextLink href={plantingPath(row.planting_id)}>{rowName(row)}</TextLink>
                  <span className="text-sm text-muted-foreground">
                    {row.property_name ?? HARVEST_COMPARISON_TEXTS.withoutProperty}
                  </span>
                  <span className="text-sm lg:hidden">
                    <Area m2={row.planted_area_m2} variant="value" unit={unit.area} />
                  </span>
                </span>
              </TableCell>
              <TableCell className="px-3 text-right max-lg:hidden">
                <Area m2={row.planted_area_m2} variant="value" unit={unit.area} />
              </TableCell>
              <TableCell className="px-3 text-right">
                <Money value={row.total} />
              </TableCell>
              <TableCell className="px-3 text-right">
                <Money value={row[unit.cost]} />
              </TableCell>
              <TableCell className="px-3 text-right">
                <Sacks hundredths={row.sacks} abbr={index === 0} />
              </TableCell>
              <TableCell className="px-3 text-right">
                <SacksPer hundredths={row[unit.sacks]} unit={unit} />
              </TableCell>
              <TableCell className="px-3 text-right">
                <CostPerSack cents={row.cost_per_sack} />
              </TableCell>
              <TableCell className="px-3 text-right">
                <ActionsMenu label={`Ações do plantio ${rowName(row)}`} entries={actionsFor(row)} />
              </TableCell>
            </TableRow>
          ))}
        </TableBody>
        <TableFooter>
          <TableRow className="hover:bg-transparent">
            <TableHead scope="row" className="px-3 font-semibold">
              {HARVEST_COMPARISON_TEXTS.total}
            </TableHead>
            <TableCell className="px-3 text-right font-semibold max-lg:hidden">
              <Area m2={totals.planted_area_m2} variant="value" unit={unit.area} />
            </TableCell>
            <TableCell className="px-3 text-right font-semibold">
              <Money value={totals.total} />
            </TableCell>
            <TableCell className="px-3 text-right font-semibold">
              <Money value={totals[unit.cost]} />
            </TableCell>
            <TableCell className="px-3 text-right font-semibold">
              <Sacks hundredths={totals.sacks} />
            </TableCell>
            <TableCell className="px-3 text-right font-semibold">
              <SacksPer hundredths={totals[unit.sacks]} unit={unit} />
            </TableCell>
            <TableCell className="px-3 text-right font-semibold">
              <CostPerSack cents={totals.cost_per_sack} />
            </TableCell>
            <TableCell />
          </TableRow>
        </TableFooter>
      </Table>
    </div>
  );
}

function ComparisonBlocks({
  rows,
  totals,
  unit,
  actionsFor,
}: {
  rows: HarvestComparisonRow[];
  totals: PlantingFigures;
  unit: UnitInfo;
  actionsFor: (row: HarvestComparisonRow) => MenuEntry[];
}) {
  return (
    <ul className="flex flex-col gap-3">
      {rows.map((row) => (
        <li key={row.planting_id} className="flex flex-col gap-3 surface p-3">
          <div className="flex items-start justify-between gap-2">
            <span className="flex min-w-0 flex-col">
              <TextLink href={plantingPath(row.planting_id)} className="min-h-11 pt-2.5 wrap-anywhere">
                {rowName(row)}
              </TextLink>
              <span className="text-sm text-muted-foreground">
                {row.property_name ?? HARVEST_COMPARISON_TEXTS.withoutProperty}
              </span>
            </span>
            <ActionsMenu label={`Ações do plantio ${rowName(row)}`} entries={actionsFor(row)} />
          </div>
          <FiguresPairs figures={row} unit={unit} />
        </li>
      ))}
      <li className="flex flex-col gap-3 rounded-lg bg-muted/50 p-3">
        <h2 className="font-semibold">{HARVEST_COMPARISON_TEXTS.total}</h2>
        <FiguresPairs figures={totals} unit={unit} />
      </li>
    </ul>
  );
}

function EditPlanting({
  row,
  onClose,
  onSaved,
}: {
  row: HarvestComparisonRow | null;
  onClose: () => void;
  onSaved: () => void;
}) {
  const planting = useQuery({ ...plantingQueryOptions(row?.planting_id ?? ""), enabled: row !== null });
  const field = useQuery({ ...fieldQueryOptions(row?.field_id ?? ""), enabled: row !== null });
  const ready = row !== null && planting.data !== undefined && (field.data !== undefined || field.isFetchedAfterMount);
  return (
    <PlantingDialog
      mode={
        ready && planting.data
          ? { kind: "edit", planting: planting.data, fieldArea: field.data?.area_m2 ?? null }
          : null
      }
      onClose={onClose}
      onSaved={onSaved}
    />
  );
}

function ComparisonList() {
  const isDesktop = useMediaQuery("(min-width: 768px)", true);
  const canCreatePlanting = useCan("field:create");
  const canCreateHarvest = useCan("harvest:create");
  const canReadHarvests = useCan("harvest:read");
  const [today] = useState(() => todayInBrasilia());
  const [{ safra, unidade }, setFilters] = useQueryStates(comparisonFilters);
  const [adding, setAdding] = useState(false);
  const [editing, setEditing] = useState<HarvestComparisonRow | null>(null);
  const harvests = useQuery({
    ...harvestListQueryOptions({ per_page: HARVEST_PAGE_SIZE }),
    enabled: canReadHarvests,
  });
  const platform = useDefaultHarvest();
  const pickDefault = (list: readonly Harvest[]) => platform.pick(list) ?? pickHarvestInProgress(list, today);
  const defaultId = harvests.isSuccess ? (pickDefault(harvests.data.data)?.id ?? null) : null;
  const listed = harvests.isSuccess && safra !== null && harvests.data.data.some((each) => each.id === safra);
  let harvestId: string | null;
  if (!canReadHarvests || harvests.isError) harvestId = safra;
  else if (!harvests.isSuccess) harvestId = null;
  else harvestId = listed ? safra : defaultId;
  const comparison = useHarvestComparison(harvestId);
  const actionsFor = useRowActions(setEditing);
  const unit = UNIT_INFO[unidade ?? "alq-paulista"];

  if (isApiError(comparison.error) && comparison.error.status === 403) return <ForbiddenState />;

  const harvest = harvests.data?.data.find((each) => each.id === harvestId) ?? null;
  const data = comparison.data;
  const addAction = canCreatePlanting && harvest ? (
    <Button type="button" className="max-sm:w-full" onClick={() => setAdding(true)}>
      {HARVEST_COMPARISON_TEXTS.addPlanting}
    </Button>
  ) : null;

  const filterArea = (
    <div className="flex flex-col gap-3 md:flex-row">
      <HarvestSelect
        variant="filter"
        label="Safra"
        required
        value={safra}
        pickDefault={pickDefault}
        onChange={(next) => void setFilters({ safra: next })}
      />
      <Select
        value={unidade ?? "alq-paulista"}
        onValueChange={(next) => void setFilters({ unidade: UNITS.find((each) => each === next) ?? null })}
      >
        <SelectTrigger aria-label={`Área: ${unit.label}`} className="w-full md:w-auto">
          <SelectValue>{`Área: ${unit.label}`}</SelectValue>
        </SelectTrigger>
        <SelectContent position="popper" align="start">
          {UNITS.map((key) => (
            <SelectItem key={key} value={key}>
              {UNIT_INFO[key].label}
            </SelectItem>
          ))}
        </SelectContent>
      </Select>
    </div>
  );

  let body;
  if (harvests.isSuccess && harvests.data.data.length === 0) {
    body = (
      <EmptyState
        icon={Sprout}
        title={HARVEST_COMPARISON_TEXTS.noHarvestTitle}
        description={HARVEST_COMPARISON_TEXTS.noHarvestText}
        action={
          canCreateHarvest ? (
            <Button asChild>
              <Link href="/estoque/safras/nova">{HARVEST_COMPARISON_TEXTS.createHarvest}</Link>
            </Button>
          ) : undefined
        }
      />
    );
  } else if (comparison.isError && !data) {
    body = <ErrorAlert message={errorMessage(comparison.error)} onRetry={() => void comparison.refetch()} />;
  } else if (!data) {
    body = (
      <div className="flex flex-col gap-3" aria-busy="true">
        {Array.from({ length: 5 }, (_, index) => (
          <Skeleton key={index} className="h-14" />
        ))}
      </div>
    );
  } else if (data.rows.length === 0) {
    body = (
      <EmptyState
        icon={LandPlot}
        title={HARVEST_COMPARISON_TEXTS.noPlantingTitle}
        description={HARVEST_COMPARISON_TEXTS.noPlantingText}
        action={
          canCreatePlanting && harvest ? (
            <Button type="button" onClick={() => setAdding(true)}>
              {HARVEST_COMPARISON_TEXTS.addPlanting}
            </Button>
          ) : undefined
        }
      />
    );
  } else {
    const someWithout = data.rows.some((row) => row.sacks === null);
    body = (
      <div className={comparison.isFetching ? "opacity-60" : undefined} aria-busy={comparison.isFetching}>
        {isDesktop ? (
          <ComparisonTable
            rows={data.rows}
            totals={data.totals}
            unit={unit}
            caption={`Talhões da ${harvestText(data.harvest_name)}: custo e produtividade`}
            actionsFor={actionsFor}
          />
        ) : (
          <ComparisonBlocks rows={data.rows} totals={data.totals} unit={unit} actionsFor={actionsFor} />
        )}
        {someWithout ? (
          <p className="mt-3 text-sm text-muted-foreground">{HARVEST_COMPARISON_TEXTS.totalNote}</p>
        ) : null}
        <p className="mt-3 text-sm text-muted-foreground">{HARVEST_COMPARISON_TEXTS.note}</p>
        {data.payroll_hidden ? (
          <p className="mt-3 text-sm text-muted-foreground">{HARVEST_COMPARISON_TEXTS.payrollHidden}</p>
        ) : null}
        <OutsideFields comparison={data} />
      </div>
    );
  }

  return (
    <div className="flex flex-col">
      <PageHeader
        title={HARVEST_COMPARISON_TEXTS.title}
        count={
          <span aria-live="polite">
            {data ? `${data.rows.length} ${data.rows.length === 1 ? "talhão" : "talhões"} na safra` : null}
          </span>
        }
        description={HARVEST_COMPARISON_TEXTS.description}
        primaryAction={addAction}
      />
      <div className="mb-4">{filterArea}</div>
      <p role="status" className="sr-only">
        {data ? `Comparação atualizada para a ${harvestText(data.harvest_name)}, em ${unit.announce}` : ""}
      </p>
      {body}
      <PlantingDialog
        mode={adding && harvest ? { kind: "from-harvest", harvest } : null}
        onClose={() => setAdding(false)}
        onSaved={() => void comparison.refetch()}
      />
      <EditPlanting row={editing} onClose={() => setEditing(null)} onSaved={() => void comparison.refetch()} />
    </div>
  );
}

export function HarvestComparisonPage() {
  const canRead = useCan("field_cost:read");
  return canRead ? <ComparisonList /> : <ForbiddenState />;
}
