"use client";

import { useQuery } from "@tanstack/react-query";
import { Info } from "lucide-react";
import Link from "next/link";
import { useRouter } from "next/navigation";
import { Fragment, useState } from "react";

import { ActionsMenu, type MenuEntry } from "@/components/shared/actions-menu";
import { DocumentTitle } from "@/components/shared/document-title";
import { ErrorAlert } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { DateTime, EmptyValue, Money, Quantity, SACA_TITLE } from "@/components/shared/formatted-values";
import { NotFoundState } from "@/components/shared/not-found-state";
import { PageBreadcrumb } from "@/components/shared/page-breadcrumb";
import { PageHeader } from "@/components/shared/page-header";
import { TextLink } from "@/components/shared/text-link";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import {
  Table,
  TableBody,
  TableCell,
  TableFooter,
  TableHead,
  TableHeader,
  TableRow,
} from "@/components/ui/table";
import { useCan, useCanAll } from "@/lib/account/active-company-context";
import { errorMessage, isApiError } from "@/lib/api/api-error";
import { formatCalendarDate } from "@/lib/formatters";
import { REGISTER_APPLICATION } from "@/lib/permissions";
import { cropLabel } from "@/lib/product-categories";
import { plantingName, plantingQueryOptions, type Planting } from "@/lib/records/plantings";
import { shortText } from "@/lib/short-text";
import { formatArea, formatAreaAll, formatHundredths } from "@/lib/units";
import { useMediaQuery } from "@/lib/use-media-query";

import type { Application } from "../api/applications";
import { plantingCostsQueryOptions, type PlantingCosts, type PlantingExpense } from "../api/plantings";
import { fieldQueryOptions } from "../api/fields";
import { useHarvestRecords } from "../api/harvest-records";
import { OPERATION_LABELS, REMOVED_FIELD_LABEL, seasonLabel, REMOVED_HARVEST_LABEL, REMOVED_PRODUCT_LABEL } from "../lib/labels";
import {
  FARMING_PATHS,
  applicationPath,
  fieldPath,
  harvestRecordPath,
  historyPath,
  newApplicationPath,
  newHarvestRecordPath,
  payablePath,
  plantingApplicationsPath,
  plantingHarvestRecordsPath,
} from "../lib/paths";
import { whenText } from "./application-parts";
import { HARVEST_RECORD_TEXTS } from "./harvest-record-parts";
import { PlantingDialog } from "@/components/shared/planting-dialog";
import { PlantingRemoveDialog } from "./planting-remove-dialog";
import { ItemCost, ItemQuantity, doseText } from "./item-parts";

export const PLANTING_PAGE_TEXTS = {
  fields: "Talhões",
  fieldsLower: "talhões",
  title: "Plantio",
  edit: "Editar plantio",
  seeField: "Ver o talhão",
  remove: "Remover plantio",
  register: "Registrar aplicação",
  more: "Mais ações",
  history: "Ver histórico",
  cost: "O custo do talhão",
  applications: "Aplicações",
  applicationsTotal: "Total das aplicações",
  applicationsNote:
    "Só as aplicações lançadas no estoque entram aqui. Veja as que esperam ou foram recusadas na lista de aplicações.",
  applicationsEmpty: "Nenhuma aplicação lançada neste talhão ainda.",
  expenses: "Despesas",
  expensesTotal: "Total das despesas",
  expensesNote:
    "Entra o valor de cada conta, paga ou não, menos os descontos e o que o fornecedor não cobrou, na data do primeiro vencimento. Os juros e as multas não entram no custo.",
  interest: "Juros e multas pagos, fora do custo:",
  expensesEmpty:
    "Nenhuma despesa ligada a este talhão. Ao registrar uma conta a pagar ou um lançamento de saída, escolha o talhão para ela aparecer aqui.",
  payrollHidden: "Sem os gastos com pessoal: você não tem permissão para ver.",
  payable: "Conta a pagar",
  outgoing: "Lançamento de saída",
  refund: "Reembolso",
  noCostPermission: "Você pode ver o plantio, mas não os custos.",
  seeApplications: "Ver a lista de aplicações",
  harvest: "A colheita",
  harvestEmpty: "Nenhuma colheita registrada.",
  registerHarvest: "Registrar colheita",
  harvestRecords: "Colheitas",
  seeHarvestRecords: "Ver todas as colheitas",
  costPerSack: "Custo por saca",
};

export function plantingLine(planting: Planting): string {
  const season = seasonLabel(planting.season);
  return [
    planting.property_name,
    [planting.crop ? cropLabel(planting.crop) : null, season].filter(Boolean).join(" · ") || null,
    `${formatAreaAll(planting.planted_area_m2)} plantados`,
    planting.planted_on ? `plantio em ${formatCalendarDate(planting.planted_on)}` : null,
    planting.cultivar ? `cultivar ${planting.cultivar}` : null,
  ]
    .filter(Boolean)
    .join(" · ");
}

function applicationHeading(application: Application): string {
  return [
    application.operation ? OPERATION_LABELS[application.operation] : null,
    formatArea(application.applied_area_m2, "hectare"),
  ]
    .filter(Boolean)
    .map((part) => ` · ${part}`)
    .join("");
}

function CostSummary({ costs }: { costs: PlantingCosts }) {
  const rows = [
    { label: "Aplicações", value: <Money value={costs.applications_total} /> },
    { label: "Despesas", value: <Money value={costs.expenses_total} /> },
    { label: "Por hectare", value: <Money value={costs.cost_per_hectare} per="ha" /> },
    {
      label: (
        <>
          Por <abbr title="alqueire paulista">alq.</abbr> paulista
        </>
      ),
      value: <Money value={costs.cost_per_alqueire_paulista} />,
    },
    {
      label: (
        <>
          Por <abbr title="alqueire mineiro">alq.</abbr> mineiro
        </>
      ),
      value: <Money value={costs.cost_per_alqueire_mineiro} />,
    },
  ];
  return (
    <section aria-labelledby="custo" className="flex flex-col gap-3">
      <h2 id="custo" className="text-lg font-semibold">
        {PLANTING_PAGE_TEXTS.cost}
      </h2>
      <dl className="flex flex-col gap-2">
        <dt className="sr-only">Total</dt>
        <dd className="text-2xl font-semibold tabular-nums">
          <Money value={costs.total} />
        </dd>
        <div className="grid max-w-md grid-cols-[auto_1fr] gap-x-6 gap-y-1 text-sm">
          {rows.map((row, index) => (
            <Fragment key={index}>
              <dt className="text-muted-foreground">{row.label}</dt>
              <dd className="text-right tabular-nums">{row.value}</dd>
            </Fragment>
          ))}
        </div>
      </dl>
    </section>
  );
}

function SacksPerArea({ hundredths, unit }: { hundredths: number | null; unit: string }) {
  if (hundredths === null) return <EmptyValue hiddenText="sem colheita" />;
  return <>{`${formatHundredths(hundredths)} sc/${unit}`}</>;
}

function HarvestFigures({ costs, planting }: { costs: PlantingCosts; planting: Planting }) {
  const canCreate = useCan("field_harvest:create");
  const hasRecords = costs.sacks !== null;
  const rows = [
    { label: "Por hectare", value: <SacksPerArea hundredths={costs.sacks_per_hectare} unit="ha" /> },
    {
      label: (
        <>
          Por <abbr title="alqueire paulista">alq.</abbr> paulista
        </>
      ),
      value: <SacksPerArea hundredths={costs.sacks_per_alqueire_paulista} unit="alq. paulista" />,
    },
    {
      label: (
        <>
          Por <abbr title="alqueire mineiro">alq.</abbr> mineiro
        </>
      ),
      value: <SacksPerArea hundredths={costs.sacks_per_alqueire_mineiro} unit="alq. mineiro" />,
    },
    {
      label: PLANTING_PAGE_TEXTS.costPerSack,
      value: costs.cost_per_sack === null ? <EmptyValue hiddenText="sem colheita" /> : <Money value={costs.cost_per_sack} per="sc" />,
    },
  ];
  return (
    <section aria-labelledby="colheita" className="flex flex-col gap-3">
      <h2 id="colheita" className="text-lg font-semibold">
        {PLANTING_PAGE_TEXTS.harvest}
      </h2>
      {hasRecords ? null : (
        <div className="flex flex-col items-start gap-3">
          <p className="text-sm">{PLANTING_PAGE_TEXTS.harvestEmpty}</p>
          {canCreate ? (
            <Button asChild variant="outline">
              <Link href={newHarvestRecordPath(planting.id)}>{PLANTING_PAGE_TEXTS.registerHarvest}</Link>
            </Button>
          ) : null}
        </div>
      )}
      <dl className="flex flex-col gap-2">
        <dt className="sr-only">Colhido</dt>
        <dd className="flex flex-wrap items-baseline gap-x-3 gap-y-1">
          <span className="text-2xl font-semibold tabular-nums">
            {costs.sacks === null ? (
              <EmptyValue hiddenText="sem colheita" />
            ) : (
              <>
                {`${formatHundredths(costs.sacks)} `}
                <abbr title={SACA_TITLE}>sc</abbr>
              </>
            )}
          </span>
          {hasRecords ? (
            <span className="text-sm text-muted-foreground tabular-nums">
              <Quantity value={costs.final_grams} unit="kg" layout="inline" />
              {" de peso final · "}
              <Quantity value={costs.net_grams} unit="kg" />
              {" líquidos"}
            </span>
          ) : null}
        </dd>
        <div className="grid max-w-md grid-cols-[auto_1fr] gap-x-6 gap-y-1 text-sm">
          {rows.map((row, index) => (
            <Fragment key={index}>
              <dt className="text-muted-foreground">{row.label}</dt>
              <dd className="text-right tabular-nums">{row.value}</dd>
            </Fragment>
          ))}
        </div>
      </dl>
    </section>
  );
}

function HarvestRecordsSection({ planting }: { planting: Planting }) {
  const isDesktop = useMediaQuery("(min-width: 768px)", true);
  const records = useHarvestRecords({ planting_id: planting.id, per_page: 10 });
  if (records.isPending) return <Skeleton className="h-32" aria-busy="true" />;
  if (!records.data) {
    return <ErrorAlert message={errorMessage(records.error)} onRetry={() => void records.refetch()} />;
  }
  const rows = records.data.data;
  const destination = (record: (typeof rows)[number]) =>
    record.destination_id === null ? "—" : (record.destination_name ?? HARVEST_RECORD_TEXTS.removedDestination);
  let body;
  if (rows.length === 0) {
    body = <p className="text-sm">{PLANTING_PAGE_TEXTS.harvestEmpty}</p>;
  } else if (isDesktop) {
    body = (
      <div className="surface overflow-clip">
        <Table>
          <caption className="sr-only">Colheitas deste talhão</caption>
          <TableHeader>
            <TableRow className="hover:bg-transparent">
              <TableHead scope="col" className="bg-muted px-3">
                Data
              </TableHead>
              <TableHead scope="col" className="bg-muted px-3">
                Ticket
              </TableHead>
              <TableHead scope="col" className="bg-muted px-3">
                Destino
              </TableHead>
              <TableHead scope="col" className="bg-muted px-3 text-right">
                Peso líquido
              </TableHead>
              <TableHead scope="col" className="bg-muted px-3 text-right">
                Peso final
              </TableHead>
            </TableRow>
          </TableHeader>
          <TableBody>
            {rows.map((record) => (
              <TableRow key={record.id} className="hover:bg-transparent">
                <TableCell className="px-3 tabular-nums">
                  <TextLink href={harvestRecordPath(record.id)}>{formatCalendarDate(record.harvested_on)}</TextLink>
                </TableCell>
                <TableCell className="px-3 whitespace-normal wrap-anywhere">{record.ticket_code ?? "—"}</TableCell>
                <TableCell className="px-3 whitespace-normal wrap-anywhere">{destination(record)}</TableCell>
                <TableCell className="px-3 text-right">
                  <Quantity value={record.net_grams} unit="kg" />
                </TableCell>
                <TableCell className="px-3 text-right">
                  <Quantity value={record.final_grams} unit="kg" />
                </TableCell>
              </TableRow>
            ))}
          </TableBody>
        </Table>
      </div>
    );
  } else {
    body = (
      <ul aria-label={PLANTING_PAGE_TEXTS.harvestRecords} className="flex flex-col gap-3">
        {rows.map((record) => (
          <li key={record.id} className="flex flex-col gap-1 surface p-3 text-sm">
            <TextLink href={harvestRecordPath(record.id)} className="min-h-11">
              {[formatCalendarDate(record.harvested_on), record.ticket_code ? `ticket ${record.ticket_code}` : null]
                .filter(Boolean)
                .join(" · ")}
            </TextLink>
            <span>{destination(record)}</span>
            <span>
              {"Final "}
              <Quantity value={record.final_grams} unit="kg" />
            </span>
            <span>
              {"Líquido "}
              <Quantity value={record.net_grams} unit="kg" />
            </span>
          </li>
        ))}
      </ul>
    );
  }
  return (
    <section aria-labelledby="colheitas" className="flex flex-col gap-3">
      <div className="flex flex-wrap items-baseline justify-between gap-2">
        <h2 id="colheitas" className="text-lg font-semibold">
          {rows.length > 0 ? `${PLANTING_PAGE_TEXTS.harvestRecords} (últimas ${rows.length})` : PLANTING_PAGE_TEXTS.harvestRecords}
        </h2>
        {rows.length > 0 ? (
          <TextLink href={plantingHarvestRecordsPath(planting.harvest_id, planting.field_id)}>
            {PLANTING_PAGE_TEXTS.seeHarvestRecords}
          </TextLink>
        ) : null}
      </div>
      {body}
    </section>
  );
}

function ApplicationsSection({ costs, planting }: { costs: PlantingCosts; planting: Planting }) {
  const isDesktop = useMediaQuery("(min-width: 768px)", true);
  const canApply = useCanAll(REGISTER_APPLICATION);
  const canList = useCan("field_application:read");
  const { applications } = costs;
  const note = (
    <p className="text-sm text-muted-foreground">
      {PLANTING_PAGE_TEXTS.applicationsNote}{" "}
      {canList ? (
        <TextLink href={plantingApplicationsPath(planting.harvest_id, planting.field_id)}>
          {PLANTING_PAGE_TEXTS.seeApplications}
        </TextLink>
      ) : null}
    </p>
  );

  let body;
  if (applications.length === 0) {
    body = (
      <div className="flex flex-col items-start gap-3">
        <p className="text-sm">{PLANTING_PAGE_TEXTS.applicationsEmpty}</p>
        {canApply ? (
          <Button asChild variant="outline">
            <Link href={newApplicationPath(planting.id)}>{PLANTING_PAGE_TEXTS.register}</Link>
          </Button>
        ) : null}
      </div>
    );
  } else if (isDesktop) {
    body = (
      <div className="surface overflow-clip">
        <Table>
          <caption className="sr-only">Aplicações lançadas neste talhão</caption>
          <TableHeader>
            <TableRow className="hover:bg-transparent">
              <TableHead scope="col" className="bg-muted px-3">
                Quando / Produto
              </TableHead>
              <TableHead scope="col" className="bg-muted px-3 max-lg:sr-only">
                Dose
              </TableHead>
              <TableHead scope="col" className="bg-muted px-3 text-right">
                Quantidade
              </TableHead>
              <TableHead scope="col" className="bg-muted px-3 text-right">
                Custo
              </TableHead>
            </TableRow>
          </TableHeader>
          {applications.map((application) => (
            <TableBody key={application.id}>
              <TableRow className="hover:bg-transparent">
                <TableHead scope="rowgroup" colSpan={3} className="px-3 font-normal whitespace-normal">
                  <TextLink href={applicationPath(application.id)}>{whenText(application)}</TextLink>
                  <span className="text-muted-foreground">{applicationHeading(application)}</span>
                </TableHead>
                <TableCell className="px-3 text-right font-medium">
                  <Money value={application.cost} />
                </TableCell>
              </TableRow>
              {application.items.map((item, index) => (
                <TableRow key={`${item.product_id}-${index}`} className="hover:bg-transparent">
                  <TableCell className="px-3 pl-6 whitespace-normal wrap-anywhere">
                    <span>{item.product_name ?? REMOVED_PRODUCT_LABEL}</span>
                    <span className="block text-sm text-muted-foreground lg:hidden">{doseText(item)}</span>
                  </TableCell>
                  <TableCell className="px-3 whitespace-normal max-lg:hidden">{doseText(item)}</TableCell>
                  <TableCell className="px-3 text-right">
                    <ItemQuantity item={item} />
                  </TableCell>
                  <TableCell className="px-3 text-right">
                    <ItemCost cost={item.cost} />
                  </TableCell>
                </TableRow>
              ))}
            </TableBody>
          ))}
          <TableFooter>
            <TableRow className="hover:bg-transparent">
              <TableHead scope="row" colSpan={3} className="px-3 font-semibold">
                {PLANTING_PAGE_TEXTS.applicationsTotal}
              </TableHead>
              <TableCell className="px-3 text-right font-semibold">
                <Money value={costs.applications_total} />
              </TableCell>
            </TableRow>
          </TableFooter>
        </Table>
      </div>
    );
  } else {
    body = (
      <ul aria-label={PLANTING_PAGE_TEXTS.applications} className="flex flex-col gap-3">
        {applications.map((application) => (
          <li key={application.id} className="flex flex-col gap-2 surface p-3">
            <h3 className="font-medium">
              <TextLink href={applicationPath(application.id)} className="min-h-11">
                {whenText(application)}
              </TextLink>
            </h3>
            <p className="text-sm">
              {applicationHeading(application).replace(/^ · /, "")}
              {" · "}
              <Money value={application.cost} />
            </p>
            <ul className="flex flex-col gap-1 text-sm">
              {application.items.map((item, index) => (
                <li key={`${item.product_id}-${index}`} className="wrap-anywhere">
                  {`${item.product_name ?? REMOVED_PRODUCT_LABEL} · ${doseText(item)} · `}
                  <ItemQuantity item={item} />
                  {" · "}
                  <ItemCost cost={item.cost} />
                </li>
              ))}
            </ul>
          </li>
        ))}
        <li className="flex justify-between rounded-lg bg-muted/50 p-3 font-semibold">
          <span>{PLANTING_PAGE_TEXTS.applicationsTotal}</span>
          <Money value={costs.applications_total} />
        </li>
      </ul>
    );
  }

  return (
    <section aria-labelledby="aplicacoes" className="flex flex-col gap-3">
      <h2 id="aplicacoes" className="text-lg font-semibold">
        {`${PLANTING_PAGE_TEXTS.applications} (${applications.length})`}
      </h2>
      {body}
      {note}
    </section>
  );
}

function ExpenseDescription({ expense }: { expense: PlantingExpense }) {
  const canSeeTitles = useCan("title:read");
  const isTitle = expense.kind === "title";
  return (
    <span className="flex flex-col">
      {isTitle && canSeeTitles ? (
        <TextLink href={payablePath(expense.id)}>{shortText(expense.description)}</TextLink>
      ) : (
        <span>{shortText(expense.description)}</span>
      )}
      <span className="text-sm text-muted-foreground">
        {isTitle
          ? PLANTING_PAGE_TEXTS.payable
          : expense.amount < 0
            ? PLANTING_PAGE_TEXTS.refund
            : PLANTING_PAGE_TEXTS.outgoing}
      </span>
    </span>
  );
}

function ExpensesSection({ costs }: { costs: PlantingCosts }) {
  const isDesktop = useMediaQuery("(min-width: 768px)", true);
  const { expenses } = costs;
  let body;
  if (expenses.length === 0) {
    body = <p className="text-sm">{PLANTING_PAGE_TEXTS.expensesEmpty}</p>;
  } else if (isDesktop) {
    body = (
      <div className="surface overflow-clip">
        <Table>
          <caption className="sr-only">Despesas ligadas a este talhão</caption>
          <TableHeader>
            <TableRow className="hover:bg-transparent">
              <TableHead scope="col" className="bg-muted px-3">
                Data
              </TableHead>
              <TableHead scope="col" className="bg-muted px-3">
                Descrição
              </TableHead>
              <TableHead scope="col" className="bg-muted px-3">
                Categoria
              </TableHead>
              <TableHead scope="col" className="bg-muted px-3 text-right">
                Valor
              </TableHead>
            </TableRow>
          </TableHeader>
          <TableBody>
            {expenses.map((expense) => (
              <TableRow key={`${expense.kind}-${expense.id}`} className="hover:bg-transparent">
                <TableCell className="px-3 align-top tabular-nums">
                  <DateTime value={expense.date} format="date" />
                </TableCell>
                <TableCell className="px-3 whitespace-normal wrap-anywhere">
                  <ExpenseDescription expense={expense} />
                </TableCell>
                <TableCell className="px-3 align-top whitespace-normal">{expense.category_name ?? "—"}</TableCell>
                <TableCell className="px-3 text-right align-top">
                  <Money value={expense.amount} />
                </TableCell>
              </TableRow>
            ))}
          </TableBody>
          <TableFooter>
            <TableRow className="hover:bg-transparent">
              <TableHead scope="row" colSpan={3} className="px-3 font-semibold">
                {PLANTING_PAGE_TEXTS.expensesTotal}
              </TableHead>
              <TableCell className="px-3 text-right font-semibold">
                <Money value={costs.expenses_total} />
              </TableCell>
            </TableRow>
          </TableFooter>
        </Table>
      </div>
    );
  } else {
    body = (
      <ul aria-label={PLANTING_PAGE_TEXTS.expenses} className="flex flex-col gap-3">
        {expenses.map((expense) => (
          <li key={`${expense.kind}-${expense.id}`} className="flex flex-col gap-1 surface p-3 text-sm">
            <ExpenseDescription expense={expense} />
            <span>
              <DateTime value={expense.date} format="date" />
              {expense.category_name ? ` · ${expense.category_name}` : ""}
            </span>
            <Money value={expense.amount} />
          </li>
        ))}
        <li className="flex justify-between rounded-lg bg-muted/50 p-3 font-semibold">
          <span>{PLANTING_PAGE_TEXTS.expensesTotal}</span>
          <Money value={costs.expenses_total} />
        </li>
      </ul>
    );
  }
  return (
    <section aria-labelledby="despesas" className="flex flex-col gap-3">
      <h2 id="despesas" className="text-lg font-semibold">
        {`${PLANTING_PAGE_TEXTS.expenses} (${expenses.length})`}
      </h2>
      {body}
      {expenses.length > 0 ? <p className="text-sm text-muted-foreground">{PLANTING_PAGE_TEXTS.expensesNote}</p> : null}
      {costs.interest_total > 0 ? (
        <p className="text-sm">
          {PLANTING_PAGE_TEXTS.interest} <Money value={costs.interest_total} />
        </p>
      ) : null}
      {costs.payroll_hidden ? (
        <p className="text-sm text-muted-foreground">{PLANTING_PAGE_TEXTS.payrollHidden}</p>
      ) : null}
    </section>
  );
}

function CostsArea({ planting }: { planting: Planting }) {
  const canSeeCosts = useCan("field_cost:read");
  const canSeeHarvests = useCan("field_harvest:read");
  const costs = useQuery({ ...plantingCostsQueryOptions(planting.id), enabled: canSeeCosts });
  const forbidden = isApiError(costs.error) && costs.error.status === 403;
  if (!canSeeCosts || forbidden) {
    return (
      <>
        <Alert variant="info" role="status">
          <Info aria-hidden="true" />
          <AlertDescription>{PLANTING_PAGE_TEXTS.noCostPermission}</AlertDescription>
        </Alert>
        {canSeeHarvests ? <HarvestRecordsSection planting={planting} /> : null}
      </>
    );
  }
  if (costs.isPending) {
    return (
      <div className="flex flex-col gap-4" aria-busy="true">
        <Skeleton className="h-32" />
        <Skeleton className="h-48" />
      </div>
    );
  }
  if (!costs.data) {
    return <ErrorAlert message={errorMessage(costs.error)} onRetry={() => void costs.refetch()} />;
  }
  return (
    <>
      <CostSummary costs={costs.data} />
      <HarvestFigures costs={costs.data} planting={planting} />
      <ApplicationsSection costs={costs.data} planting={planting} />
      <ExpensesSection costs={costs.data} />
      {canSeeHarvests ? <HarvestRecordsSection planting={planting} /> : null}
    </>
  );
}

function Breadcrumb({ planting }: { planting: Planting | null }) {
  if (!planting) {
    return <PageBreadcrumb trail={[{ label: PLANTING_PAGE_TEXTS.fields, href: FARMING_PATHS.fields }]} current={PLANTING_PAGE_TEXTS.title} />;
  }
  return (
    <PageBreadcrumb
      trail={[
        { label: PLANTING_PAGE_TEXTS.fields, href: FARMING_PATHS.fields },
        { label: planting.field_name ?? REMOVED_FIELD_LABEL, href: fieldPath(planting.field_id) },
      ]}
      current={planting.harvest_name ?? REMOVED_HARVEST_LABEL}
    />
  );
}

function PlantingView({ planting, onChanged }: { planting: Planting; onChanged: () => void }) {
  const router = useRouter();
  const canApply = useCanAll(REGISTER_APPLICATION);
  const canCreateHarvest = useCan("field_harvest:create");
  const canUpdate = useCan("field:update");
  const canDelete = useCan("field:delete");
  const canSeeHistory = useCan("change_record:read");
  const [editing, setEditing] = useState(false);
  const field = useQuery({ ...fieldQueryOptions(editing ? planting.field_id : ""), enabled: canUpdate && editing });
  const fieldArea = field.data?.area_m2 ?? (field.isFetchedAfterMount ? null : undefined);
  const [removing, setRemoving] = useState(false);
  const title = plantingName(planting);
  const menu: MenuEntry[] = [
    ...(canUpdate ? [{ kind: "action" as const, label: PLANTING_PAGE_TEXTS.edit, onSelect: () => setEditing(true) }] : []),
    { kind: "link", label: PLANTING_PAGE_TEXTS.seeField, href: fieldPath(planting.field_id) },
    ...(canSeeHistory
      ? [{ kind: "link" as const, label: PLANTING_PAGE_TEXTS.history, href: historyPath("planting", planting.id) }]
      : []),
    ...(canDelete ? [{ kind: "destructive" as const, label: PLANTING_PAGE_TEXTS.remove, onSelect: () => setRemoving(true) }] : []),
  ];
  return (
    <div className="mx-auto flex w-full max-w-4xl flex-col gap-8">
      <DocumentTitle title={title} />
      <PageHeader
        className="pb-0"
        title={title}
        badges={planting.crop ? <Badge variant="outline">{cropLabel(planting.crop)}</Badge> : null}
        description={plantingLine(planting)}
        breadcrumb={<Breadcrumb planting={planting} />}
        primaryAction={
          canApply || canCreateHarvest ? (
            <div className="flex gap-2 max-sm:flex-col">
              {canApply ? (
                <Button asChild className="max-sm:w-full">
                  <Link href={newApplicationPath(planting.id)}>{PLANTING_PAGE_TEXTS.register}</Link>
                </Button>
              ) : null}
              {canCreateHarvest ? (
                <Button asChild variant="outline" className="max-sm:w-full">
                  <Link href={newHarvestRecordPath(planting.id)}>{PLANTING_PAGE_TEXTS.registerHarvest}</Link>
                </Button>
              ) : null}
            </div>
          ) : null
        }
        actions={<ActionsMenu label={PLANTING_PAGE_TEXTS.more} entries={menu} />}
        actionsBesideTitle
      />
      <CostsArea planting={planting} />
      <PlantingDialog
        mode={editing ? { kind: "edit", planting, fieldArea } : null}
        onClose={() => setEditing(false)}
        onSaved={onChanged}
      />
      <PlantingRemoveDialog
        planting={removing ? planting : null}
        fromPlantingPage
        onClose={() => setRemoving(false)}
        onRemoved={() => router.push(fieldPath(planting.field_id))}
      />
    </div>
  );
}

function PlantingLoader({ id }: { id: string }) {
  const planting = useQuery(plantingQueryOptions(id));
  if (planting.isPending) {
    return (
      <div className="mx-auto flex w-full max-w-4xl flex-col gap-8">
        <div className="flex flex-col gap-3">
          <Breadcrumb planting={null} />
          <h1 className="text-xl font-semibold tracking-tight sm:text-2xl">{PLANTING_PAGE_TEXTS.title}</h1>
        </div>
        <Skeleton className="h-32" />
        <Skeleton className="h-48" />
      </div>
    );
  }
  if (isApiError(planting.error) && planting.error.status === 403) return <ForbiddenState />;
  if (isApiError(planting.error) && planting.error.status === 404) {
    return <NotFoundState listName={PLANTING_PAGE_TEXTS.fieldsLower} listHref={FARMING_PATHS.fields} />;
  }
  if (!planting.data) {
    return (
      <div className="mx-auto w-full max-w-4xl">
        <PageHeader title={PLANTING_PAGE_TEXTS.title} breadcrumb={<Breadcrumb planting={null} />} />
        <ErrorAlert message={errorMessage(planting.error)} onRetry={() => void planting.refetch()} />
      </div>
    );
  }
  return <PlantingView planting={planting.data} onChanged={() => void planting.refetch()} />;
}

export function PlantingPage({ id }: { id: string }) {
  const canRead = useCan("field:read");
  return canRead ? <PlantingLoader id={id} /> : <ForbiddenState />;
}

