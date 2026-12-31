import { CalendarCheck, CalendarX2, CircleDashed, Coffee, Flag, Plane, type LucideIcon } from "lucide-react";
import { useId, type ReactNode } from "react";

import { Duration, EmptyValue } from "@/components/shared/formatted-values";
import { StatusBadge } from "@/components/shared/status-badge";
import { cn } from "@/lib/utils";

import type { DaySituation, SheetDay, TimeSheet } from "../api/time-clock";
import {
  DIFFERENCE_NOTE,
  SITUATION_LABELS,
  comparedPeriod,
  countsText,
  differenceText,
  spokenDifference,
} from "../lib/expected-hours";

const SITUATION_ICONS: Readonly<Record<DaySituation, LucideIcon>> = {
  vacation: Plane,
  day_off: Coffee,
  justified_absence: CalendarCheck,
  absence: CalendarX2,
  holiday: Flag,
  missing: CircleDashed,
};

export function DaySituationBadge({ situation }: { situation: DaySituation }) {
  return (
    <StatusBadge
      variant="outline"
      icon={SITUATION_ICONS[situation]}
      label={SITUATION_LABELS[situation]}
      className="self-start"
    />
  );
}

export function Expected({ day }: { day: SheetDay }) {
  return <Duration minutes={day.expected_minutes} emptyText="sem horário previsto" />;
}

export function Worked({ day }: { day: SheetDay }) {
  const worked = day.pairs.length > 0 || day.difference_minutes != null;
  return worked ? <Duration minutes={day.minutes} /> : <EmptyValue />;
}

export function Difference({ minutes }: { minutes: number | null | undefined }) {
  if (minutes == null) return <EmptyValue hiddenText="não calculada" />;
  return (
    <span className="tabular-nums">
      <span aria-hidden="true">{differenceText(minutes)}</span>
      <span className="sr-only">{spokenDifference(minutes)}</span>
    </span>
  );
}

function Figure({ label, children }: { label: string; children: ReactNode }) {
  return (
    <span className="flex min-w-20 flex-1 flex-col">
      <span className="text-sm text-muted-foreground">{label}</span>
      {children}
    </span>
  );
}

export function DayFigures({ day }: { day: SheetDay }) {
  return (
    <span className="flex flex-wrap gap-x-3 gap-y-1">
      <Figure label="Previsto">
        <Expected day={day} />
      </Figure>
      <Figure label="Trabalhado">
        <Worked day={day} />
      </Figure>
      <Figure label="Diferença">
        <Difference minutes={day.difference_minutes} />
      </Figure>
    </span>
  );
}

export function MonthTotals({ sheet, className }: { sheet: TimeSheet; className?: string }) {
  const id = useId();
  const totals = sheet.totals;
  if (!totals?.hours) return null;
  const { expected_minutes, worked_minutes, difference_minutes, from } = totals.hours;
  const counts = countsText(totals.situations);
  return (
    <section aria-labelledby={id} className={cn("surface flex flex-col gap-1 p-4", className)}>
      <h2 id={id} className="font-medium">
        {comparedPeriod(sheet.month, from, totals.until)}
      </h2>
      <p>
        {"Previsto "}
        <Duration minutes={expected_minutes} />
        {" · Trabalhado "}
        <Duration minutes={worked_minutes} />
        {" · Diferença "}
        <Difference minutes={difference_minutes} />
      </p>
      {counts ? <p>{counts}</p> : null}
      <p className="text-sm text-muted-foreground">{DIFFERENCE_NOTE}</p>
    </section>
  );
}
