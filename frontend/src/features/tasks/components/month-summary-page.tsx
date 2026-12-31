"use client";

import { ChartColumn, ChevronLeft, ChevronRight } from "lucide-react";
import Link from "next/link";
import { createParser, useQueryState } from "nuqs";
import { useId, useState } from "react";

import { EmptyState } from "@/components/shared/empty-state";
import { ErrorAlert } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { LoadingState } from "@/components/shared/loading-state";
import { PageHeader } from "@/components/shared/page-header";
import { SectionNav } from "@/components/shared/section-nav";
import { Button } from "@/components/ui/button";
import { Label } from "@/components/ui/label";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Table, TableBody, TableCaption, TableCell, TableFooter, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { useCan } from "@/lib/account/active-company-context";
import { isForbidden } from "@/lib/account/refresh-permissions";
import { errorMessage } from "@/lib/api/api-error";
import { formatCount } from "@/lib/formatters";
import { addMonths, currentMonthInBrasilia, isYearMonth, monthEnd, monthTitle, spokenMonth } from "@/lib/month";
import { cn } from "@/lib/utils";

import { useTaskSummary, type Figures, type TaskSummary } from "../api/tasks";
import { LINK_CLASS } from "@/components/shared/text-link";
import { CreateLink } from "@/components/shared/list-parts";
import { TASK_PAGES, TASK_PAGES_LABEL } from "./tasks-page";
import { refKey } from "../api/people";
import { NEW_TASK_PATH, NO_AREA_LABEL, TASKS_PATH } from "../lib/labels";
import { personLabel, personSpoken } from "../lib/person-label";
import { EMPLOYEE_FILTER_PREFIX } from "./responsible-filter";

export const MONTHS_SHOWN = 24;
export const NOW_NOTE = "Abertas, Atrasadas e Vencem hoje são de agora, qualquer que seja o mês.";
export const COUNT_NOTE = "Uma tarefa de duas pessoas conta uma vez na linha de cada uma e uma vez no total.";
export const NO_PERCENT = "nenhuma concluída com prazo";
export const REMOVED_PERSON = "pessoa removida";

type FigureKey = keyof Figures;

const monthParser = createParser({
  parse: (value: string) => (isYearMonth(value) ? value : null),
  serialize: (value: string) => value,
});

const COLUMNS: readonly { key: FigureKey; label: string; phrase: string }[] = [
  { key: "open", label: "Abertas", phrase: "tarefas abertas" },
  { key: "overdue", label: "Atrasadas", phrase: "tarefas atrasadas" },
  { key: "due_today", label: "Vencem hoje", phrase: "tarefas que vencem hoje" },
  { key: "created_in_month", label: "Criadas", phrase: "tarefas criadas no mês" },
  { key: "concluded_in_month", label: "Concluídas", phrase: "tarefas concluídas no mês" },
  { key: "on_time_percent", label: "% no prazo", phrase: "no prazo" },
];

function linkFor(key: FigureKey, filter: string, month: string): string | null {
  if (key === "open") return `${TASKS_PATH}?${filter}`;
  if (key === "overdue") return `${TASKS_PATH}?${filter}&situacao=overdue`;
  if (key === "due_today") return `${TASKS_PATH}?${filter}&situacao=due_today`;
  if (key === "created_in_month") {
    return `${TASKS_PATH}?${filter}&status=all&periodo=personalizado&de=${month}-01&ate=${monthEnd(month)}`;
  }
  return null;
}

function Percent({ value }: { value: number | null }) {
  if (value === null) {
    return (
      <span>
        <span aria-hidden="true">—</span>
        <span className="sr-only">{NO_PERCENT}</span>
      </span>
    );
  }
  return <>{`${formatCount(value)}%`}</>;
}

type Row = { id: string; name: React.ReactNode; spoken: string; filter: string | null; figures: Figures };

function FigureValue({ row, column, month }: { row: Row; column: (typeof COLUMNS)[number]; month: string }) {
  const value = row.figures[column.key];
  if (column.key === "on_time_percent") return <Percent value={value} />;
  const count = value ?? 0;
  const href = row.filter && count > 0 ? linkFor(column.key, row.filter, month) : null;
  if (!href) return <>{formatCount(count)}</>;
  const preposition = row.filter?.startsWith("area=") ? "em" : "de";
  return (
    <Link href={href} className={LINK_CLASS} aria-label={`${formatCount(count)}, ${column.phrase} ${preposition} ${row.spoken}`}>
      {formatCount(count)}
    </Link>
  );
}

function FiguresTable({
  title,
  caption,
  head,
  rows,
  total,
  month,
}: {
  title: string;
  caption: string;
  head: string;
  rows: Row[];
  total: Figures;
  month: string;
}) {
  const totalRow: Row = { id: "total", name: "Total", spoken: "Total", filter: null, figures: total };
  return (
    <section className="flex flex-col gap-3">
      <h2 className="text-lg font-semibold">{title}</h2>
      <div className="hidden surface md:block">
        <Table>
          <TableCaption className="sr-only">{caption}</TableCaption>
          <TableHeader>
            <TableRow>
              <TableHead scope="col">{head}</TableHead>
              {COLUMNS.map((column) => (
                <TableHead key={column.key} scope="col" className="text-right">
                  {column.label}
                </TableHead>
              ))}
            </TableRow>
          </TableHeader>
          <TableBody>
            {rows.map((row) => (
              <TableRow key={row.id}>
                <TableHead scope="row" className="font-normal whitespace-normal">
                  {row.name}
                </TableHead>
                {COLUMNS.map((column) => (
                  <TableCell key={column.key} className="text-right tabular-nums">
                    <FigureValue row={row} column={column} month={month} />
                  </TableCell>
                ))}
              </TableRow>
            ))}
          </TableBody>
          <TableFooter>
            <TableRow>
              <TableHead scope="row">Total</TableHead>
              {COLUMNS.map((column) => (
                <TableCell key={column.key} className="text-right font-medium tabular-nums">
                  <FigureValue row={totalRow} column={column} month={month} />
                </TableCell>
              ))}
            </TableRow>
          </TableFooter>
        </Table>
      </div>
      <ul className="flex flex-col gap-3 md:hidden">
        {[...rows, totalRow].map((row) => (
          <li key={row.id} className="surface p-3">
            <h3 className="mb-2 font-medium">{row.name}</h3>
            <dl className="grid grid-cols-3 gap-2">
              {COLUMNS.map((column) => (
                <div key={column.key} className="flex flex-col">
                  <dt className="text-sm text-muted-foreground">{column.label}</dt>
                  <dd className="tabular-nums">
                    <FigureValue row={row} column={column} month={month} />
                  </dd>
                </div>
              ))}
            </dl>
          </li>
        ))}
      </ul>
    </section>
  );
}

function FigureList({ figures, keys }: { figures: Figures; keys: readonly FigureKey[] }) {
  return (
    <dl className="grid grid-cols-3 gap-4">
      {keys.map((key) => {
        const column = COLUMNS.find((candidate) => candidate.key === key);
        return (
          <div key={key} className="flex flex-col">
            <dt className="text-sm text-muted-foreground">{column?.label}</dt>
            <dd className="text-2xl font-semibold tabular-nums">
              {key === "on_time_percent" ? <Percent value={figures[key]} /> : formatCount(figures[key] ?? 0)}
            </dd>
          </div>
        );
      })}
    </dl>
  );
}

function isEmpty(summary: TaskSummary): boolean {
  const { total } = summary;
  return (
    summary.responsibles.length === 0 &&
    summary.areas.length === 0 &&
    total.open === 0 &&
    total.overdue === 0 &&
    total.due_today === 0 &&
    total.created_in_month === 0 &&
    total.concluded_in_month === 0
  );
}

function personRow(person: TaskSummary["responsibles"][number], index: number): Row {
  const label = personLabel(person);
  const name =
    person.name === null && person.kind === "member" ? (
      <span>
        <span aria-hidden="true">—</span>
        <span className="sr-only">{REMOVED_PERSON}</span>
      </span>
    ) : (
      label
    );
  const current = person.status === "active" && person.name !== null;
  const filter = !current
    ? null
    : person.kind === "employee"
      ? `responsavel=${EMPLOYEE_FILTER_PREFIX}${person.id}`
      : `responsavel=${person.id}`;
  return {
    id: person.id ? refKey(person) : `hidden:${index}`,
    name,
    spoken: personSpoken(person),
    filter,
    figures: person.figures,
  };
}

function MonthControl({ month, current, onChange }: { month: string; current: string; onChange: (month: string) => void }) {
  const id = useId();
  const options = Array.from({ length: MONTHS_SHOWN }, (_, index) => addMonths(current, -index));
  const oldest = options[options.length - 1];
  return (
    <div className="flex flex-col gap-2">
      <div className="flex flex-wrap items-center gap-2">
        <Label htmlFor={id}>Mês</Label>
        <Button
          type="button"
          variant="ghost"
          size="icon"
          aria-label="Mês anterior"
          disabled={month <= oldest}
          onClick={() => onChange(addMonths(month, -1))}
          className="max-md:size-11"
        >
          <ChevronLeft aria-hidden="true" />
        </Button>
        <Select value={month} onValueChange={onChange}>
          <SelectTrigger id={id} className="w-52 max-md:h-11">
            <SelectValue>{monthTitle(month)}</SelectValue>
          </SelectTrigger>
          <SelectContent position="popper" align="start">
            {options.map((option) => (
              <SelectItem key={option} value={option}>
                {monthTitle(option)}
              </SelectItem>
            ))}
          </SelectContent>
        </Select>
        <Button
          type="button"
          variant="ghost"
          size="icon"
          aria-label="Próximo mês"
          disabled={month >= current}
          onClick={() => onChange(addMonths(month, 1))}
          className="max-md:size-11"
        >
          <ChevronRight aria-hidden="true" />
        </Button>
      </div>
      <p className="text-sm text-muted-foreground">{NOW_NOTE}</p>
      <p aria-live="polite" className="sr-only">
        {monthTitle(month)}
      </p>
    </div>
  );
}

function Summary() {
  const canCreate = useCan("task:create");
  const [current] = useState(() => currentMonthInBrasilia());
  const oldest = addMonths(current, -(MONTHS_SHOWN - 1));
  const [chosen, setChosen] = useQueryState("mes", monthParser);
  const month = chosen && chosen <= current && chosen >= oldest ? chosen : current;
  const summary = useTaskSummary({ month });

  if (isForbidden(summary.error)) return <ForbiddenState />;

  const data = summary.data;
  const spoken = spokenMonth(month);
  const busy = summary.isFetching && data !== undefined;

  const body = summary.isPending ? (
    <div className="flex flex-col gap-6">
      <LoadingState rows={4} mobileRows={4} />
      <LoadingState rows={4} mobileRows={4} />
    </div>
  ) : summary.isError || !data ? (
    <ErrorAlert message={errorMessage(summary.error)} onRetry={() => void summary.refetch()} />
  ) : isEmpty(data) ? (
    <EmptyState
      icon={ChartColumn}
      title="Nada neste mês"
      description="Nenhuma tarefa foi criada nem concluída neste mês, e não há tarefa aberta."
      action={canCreate ? <CreateLink href={NEW_TASK_PATH}>Registrar tarefa</CreateLink> : null}
    />
  ) : (
    <div aria-busy={busy || undefined} className={cn("flex flex-col gap-8", busy && "opacity-60")}>
      <section className="flex flex-col gap-3">
        <h2 className="text-lg font-semibold">Agora</h2>
        <FigureList figures={data.total} keys={["open", "overdue", "due_today"]} />
      </section>
      <section className="flex flex-col gap-3">
        <h2 className="text-lg font-semibold">{`Em ${spoken}`}</h2>
        <FigureList figures={data.total} keys={["created_in_month", "concluded_in_month", "on_time_percent"]} />
      </section>
      <FiguresTable
        title="Por responsável"
        caption={`Tarefas por responsável em ${spoken}`}
        head="Pessoa"
        rows={data.responsibles.map(personRow)}
        total={data.total}
        month={month}
      />
      <FiguresTable
        title="Por área"
        caption={`Tarefas por área em ${spoken}`}
        head="Área"
        rows={data.areas.map((area) => ({
          id: area.id ?? NO_AREA_LABEL,
          name: area.name ?? NO_AREA_LABEL,
          spoken: area.name ?? NO_AREA_LABEL,
          filter: area.id ? `area=${area.id}` : null,
          figures: area.figures,
        }))}
        total={data.total}
        month={month}
      />
      <p className="text-sm text-muted-foreground">{COUNT_NOTE}</p>
    </div>
  );

  return (
    <div className="flex max-w-5xl flex-col">
      <PageHeader title="Resumo do mês" />
      <SectionNav label={TASK_PAGES_LABEL} links={TASK_PAGES} />
      <div className="mb-6">
        <MonthControl month={month} current={current} onChange={(next) => void setChosen(next === current ? null : next)} />
      </div>
      {body}
    </div>
  );
}

export function MonthSummaryPage() {
  const canRead = useCan("task:read");
  return canRead ? <Summary /> : <ForbiddenState />;
}
