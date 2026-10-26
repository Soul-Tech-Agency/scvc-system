"use client";

import Link from "next/link";
import { useRouter, useSearchParams } from "next/navigation";
import { useEffect, useRef, useState } from "react";

import { ErrorAlert } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { LabeledValue, LabeledValueList } from "@/components/shared/labeled-value";
import { NotFoundState } from "@/components/shared/not-found-state";
import { PageBreadcrumb } from "@/components/shared/page-breadcrumb";
import { PageHeader } from "@/components/shared/page-header";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import { Table, TableBody, TableCaption, TableCell, TableFooter, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { useCan } from "@/lib/account/active-company-context";
import { errorMessage, isApiError } from "@/lib/api/api-error";
import { formatCalendarDate } from "@/lib/formatters";
import { useMediaQuery } from "@/lib/use-media-query";
import { useNow } from "@/lib/use-now";
import { cn } from "@/lib/utils";

import { useShift, type Reading, type Shift } from "../api/shifts";
import {
  PERIOD_LABELS,
  REMOVED_DRYER,
  REMOVED_PERSON,
  REMOVED_SILO,
  formatMoisture,
  formatPoints,
  formatTemperature,
  isInProgress,
  shiftTitle,
  shiftWindowText,
  temperatureNames,
} from "../lib/labels";
import { SHIFTS_PATH, auditHref, newReadingHref, readingHref } from "../lib/paths";
import { isArrived, readingAt, slotsOf, type Slot } from "../lib/slots";
import { ActionsMenu, type MenuEntry } from "@/components/shared/actions-menu";
import { Missing, Muted } from "./muted-text";
import { RemoveReadingDialog } from "./remove-reading-dialog";
import { RemoveShiftDialog } from "./remove-shift-dialog";
import { InProgressBadge } from "./shift-badges";
import { ShiftEditDialog } from "./shift-edit-dialog";

export const SHIFT_TEXTS = {
  addReading: "Adicionar leitura",
  data: "Dados do turno",
  averages: "Médias do turno",
  noReading: "Sem leitura",
  notYet: "Ainda não chegou",
  firstReading: "Nenhuma leitura ainda. Registre a primeira no horário que chegou.",
};

export const SAVED_PARAM = "salva";

type Row = { slot: Slot; reading: Reading | undefined; arrived: boolean };

function missingText(count: number): string {
  return count === 1 ? "1 horário sem leitura." : `${count} horários sem leitura.`;
}

function MoistureValue({ value }: { value: string | null }) {
  return value === null ? <Missing hidden="não medida" /> : <>{formatMoisture(value)}</>;
}

function TemperatureValue({ value }: { value: string | null | undefined }) {
  return value == null ? <Missing hidden="não medida" /> : <>{formatTemperature(value)}</>;
}

function AverageValue({ value, format }: { value: string | null; format: (value: string) => string }) {
  return value === null ? <Missing hidden="sem leituras" /> : <>{format(value)}</>;
}

function SlotTime({ shift, row, canUpdate, focusRef }: { shift: Shift; row: Row; canUpdate: boolean; focusRef?: (node: HTMLElement | null) => void }) {
  const label = row.slot.nextDay ? `${row.slot.time}, ${row.slot.date}` : row.slot.time;
  const content = (
    <span className="flex flex-col">
      <span aria-hidden={row.slot.nextDay || undefined}>{row.slot.time}</span>
      {row.slot.nextDay ? (
        <>
          <span aria-hidden="true" className="text-xs text-muted-foreground">
            {row.slot.date}
          </span>
          <span className="sr-only">{label}</span>
        </>
      ) : null}
    </span>
  );
  if (row.reading && canUpdate) {
    return (
      <Link
        ref={focusRef}
        href={readingHref(shift.id, row.reading.id)}
        aria-label={`Editar a leitura das ${label}`}
        className="inline-flex rounded-sm font-medium text-primary underline-offset-4 hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring max-md:min-h-11 max-md:items-center"
      >
        {content}
      </Link>
    );
  }
  return (
    <span ref={focusRef} tabIndex={row.reading ? -1 : undefined} className="font-medium focus:outline-none">
      {content}
    </span>
  );
}

function useReadingEntries(onRemove: (reading: Reading) => void, shift: Shift) {
  const canUpdate = useCan("drying_shift:update");
  return (reading: Reading): MenuEntry[] =>
    canUpdate
      ? [
          { kind: "link", label: "Editar leitura", href: readingHref(shift.id, reading.id) },
          { kind: "destructive", label: "Remover leitura", onSelect: () => onRemove(reading) },
        ]
      : [];
}

function AddButton({ shift, row, wide }: { shift: Shift; row: Row; wide?: boolean }) {
  return (
    <Button asChild variant="outline" size="sm" className={cn(wide && "h-11 w-full")}>
      <Link href={newReadingHref(shift.id, row.slot.time)} aria-label={`Adicionar leitura das ${row.slot.time}`}>
        Adicionar
      </Link>
    </Button>
  );
}

function ReadingsTable({
  shift,
  rows,
  names,
  canCreate,
  canUpdate,
  entriesFor,
  focusRef,
  focusId,
  describedBy,
}: {
  shift: Shift;
  rows: Row[];
  names: readonly string[];
  canCreate: boolean;
  canUpdate: boolean;
  entriesFor: (reading: Reading) => MenuEntry[];
  focusRef: (node: HTMLElement | null) => void;
  focusId: string | null;
  describedBy?: string;
}) {
  const time = (row: Row) => (row.slot.nextDay ? `${row.slot.time}, ${row.slot.date}` : row.slot.time);
  return (
    <div className="overflow-x-auto rounded-lg border">
      <Table aria-describedby={describedBy}>
        <TableCaption className="sr-only">{`Leituras do turno ${shiftTitle(shift)} no ${shift.dryer_name ?? REMOVED_DRYER}`}</TableCaption>
        <TableHeader>
          <TableRow>
            <TableHead scope="col" className="sticky left-0 bg-background">
              Hora
            </TableHead>
            <TableHead scope="col" className="text-right">
              Umidade de entrada
            </TableHead>
            <TableHead scope="col" className="text-right">
              Umidade de saída
            </TableHead>
            {names.map((name) => (
              <TableHead key={name} scope="col" className="text-right">
                {name}
              </TableHead>
            ))}
            <TableHead scope="col">Silo</TableHead>
            <TableHead scope="col" className="text-right">
              <span className="sr-only">Ações</span>
            </TableHead>
          </TableRow>
        </TableHeader>
        <TableBody>
          {rows.map((row) => {
            if (row.reading) {
              const reading = row.reading;
              return (
                <TableRow key={row.slot.index}>
                  <TableCell className="sticky left-0 bg-background tabular-nums">
                    <SlotTime shift={shift} row={row} canUpdate={canUpdate} focusRef={reading.id === focusId ? focusRef : undefined} />
                  </TableCell>
                  <TableCell className="text-right tabular-nums">
                    <MoistureValue value={reading.moisture_in} />
                  </TableCell>
                  <TableCell className="text-right tabular-nums">
                    <MoistureValue value={reading.moisture_out} />
                  </TableCell>
                  {names.map((name, index) => (
                    <TableCell key={name} className="text-right tabular-nums">
                      <TemperatureValue value={reading.temperatures[index]} />
                    </TableCell>
                  ))}
                  <TableCell>{reading.silo_id === null ? <Missing hidden="sem silo" /> : reading.silo_name ?? <Muted>{REMOVED_SILO}</Muted>}</TableCell>
                  <TableCell className="text-right">
                    <ActionsMenu label={`Ações da leitura das ${time(row)}`} entries={entriesFor(reading)} />
                  </TableCell>
                </TableRow>
              );
            }
            return (
              <TableRow key={row.slot.index} className="text-muted-foreground">
                <TableCell className="sticky left-0 bg-background tabular-nums">
                  <SlotTime shift={shift} row={row} canUpdate={false} />
                </TableCell>
                <TableCell colSpan={names.length + 3}>{row.arrived ? SHIFT_TEXTS.noReading : SHIFT_TEXTS.notYet}</TableCell>
                <TableCell className="text-right">{row.arrived && canCreate ? <AddButton shift={shift} row={row} /> : null}</TableCell>
              </TableRow>
            );
          })}
        </TableBody>
        <TableFooter>
          <TableRow>
            <TableHead scope="row" className="sticky left-0 bg-muted">
              Média
            </TableHead>
            <TableCell className="text-right tabular-nums">
              <AverageValue value={shift.avg_moisture_in} format={formatMoisture} />
            </TableCell>
            <TableCell className="text-right tabular-nums">
              <AverageValue value={shift.avg_moisture_out} format={formatMoisture} />
            </TableCell>
            <TableCell colSpan={names.length + 2} className="text-right tabular-nums">
              {"Pontos retirados: "}
              <AverageValue value={shift.points_removed} format={formatPoints} />
            </TableCell>
          </TableRow>
        </TableFooter>
      </Table>
    </div>
  );
}

function ReadingsList({
  shift,
  rows,
  names,
  canCreate,
  canUpdate,
  entriesFor,
  focusRef,
  focusId,
  upcoming,
}: {
  shift: Shift;
  rows: Row[];
  names: readonly string[];
  canCreate: boolean;
  canUpdate: boolean;
  entriesFor: (reading: Reading) => MenuEntry[];
  focusRef: (node: HTMLElement | null) => void;
  focusId: string | null;
  upcoming: string | null;
}) {
  return (
    <>
      <ul aria-label="Leituras" className="flex flex-col divide-y rounded-lg border">
        {rows
          .filter((row) => row.arrived || row.reading)
          .map((row) => {
            const reading = row.reading;
            if (!reading) {
              return (
                <li key={row.slot.index} className="flex min-h-14 flex-col gap-2 p-3">
                  <span className="flex gap-1">
                    <SlotTime shift={shift} row={row} canUpdate={false} />
                    <span className="text-muted-foreground">{`· ${SHIFT_TEXTS.noReading}`}</span>
                  </span>
                  {canCreate ? <AddButton shift={shift} row={row} wide /> : null}
                </li>
              );
            }
            return (
              <li key={row.slot.index} className="flex flex-col gap-2 p-3">
                <div className="flex items-start justify-between gap-3">
                  <h3 className="tabular-nums">
                    <SlotTime shift={shift} row={row} canUpdate={canUpdate} focusRef={reading.id === focusId ? focusRef : undefined} />
                  </h3>
                  <ActionsMenu label={`Ações da leitura das ${row.slot.time}`} entries={entriesFor(reading)} />
                </div>
                {reading.silo_id !== null ? <span>{reading.silo_name ?? <Muted>{REMOVED_SILO}</Muted>}</span> : null}
                <span className="tabular-nums">{`Umidade ${formatMoisture(reading.moisture_in)} → ${formatMoisture(reading.moisture_out)}`}</span>
                <dl className="grid grid-cols-3 gap-2">
                  {names.map((name, index) => (
                    <div key={name} className="flex flex-col">
                      <dt className="text-sm text-muted-foreground">{name}</dt>
                      <dd className="tabular-nums">
                        <TemperatureValue value={reading.temperatures[index]} />
                      </dd>
                    </div>
                  ))}
                </dl>
              </li>
            );
          })}
      </ul>
      {upcoming ? <p className="text-sm text-muted-foreground">{upcoming}</p> : null}
    </>
  );
}

function ShiftSkeleton() {
  return (
    <div role="status" aria-busy="true" className="flex flex-col gap-6">
      <span className="sr-only">Carregando…</span>
      <Skeleton className="h-32" />
      <Skeleton className="h-20" />
      {Array.from({ length: 4 }, (_, index) => (
        <Skeleton key={index} className="h-10" />
      ))}
    </div>
  );
}

function ShiftSheet({ shift, fetching, refetch }: { shift: Shift; fetching: boolean; refetch: () => void }) {
  const router = useRouter();
  const searchParams = useSearchParams();
  const now = useNow();
  const isDesktop = useMediaQuery("(min-width: 768px)", true);
  const canCreate = useCan("drying_shift:create");
  const canUpdate = useCan("drying_shift:update");
  const canDelete = useCan("drying_shift:delete");
  const canSeeHistory = useCan("change_record:read");
  const [editing, setEditing] = useState(false);
  const [removingShift, setRemovingShift] = useState(false);
  const [removingReading, setRemovingReading] = useState<Reading | null>(null);
  const [confirmingReading, setConfirmingReading] = useState(false);
  const focused = useRef(false);
  const focusId = searchParams.get(SAVED_PARAM);
  const entriesFor = useReadingEntries((reading) => {
    setRemovingReading(reading);
    setConfirmingReading(true);
  }, shift);

  const slots = slotsOf(shift.starts_at);
  const rows: Row[] = slots.map((slot) => ({ slot, reading: readingAt(slot, shift.readings), arrived: isArrived(slot, now) }));
  const missing = rows.filter((row) => row.arrived && !row.reading).length;
  const firstUpcoming = rows.find((row) => !row.arrived);
  const upcoming = firstUpcoming ? `Próximos horários: ${firstUpcoming.slot.time} às ${slots[slots.length - 1].time}.` : null;
  const names = temperatureNames(shift.temperature_names);
  const saved = shift.readings.find((reading) => reading.id === focusId);
  const savedRow = saved ? rows.find((row) => row.reading?.id === saved.id) : undefined;
  const dryer = shift.dryer_name ?? REMOVED_DRYER;
  const inProgress = isInProgress(shift, now);

  const focusRef = (node: HTMLElement | null) => {
    if (!node || focused.current) return;
    focused.current = true;
    node.scrollIntoView?.({ block: "center" });
    node.focus();
  };

  useEffect(() => {
    focused.current = false;
  }, [focusId]);

  const menu: MenuEntry[] = [
    ...(canUpdate ? [{ kind: "action" as const, label: "Editar dados do turno", onSelect: () => setEditing(true) }] : []),
    ...(canSeeHistory ? [{ kind: "link" as const, label: "Ver histórico", href: auditHref("shift", shift.id) }] : []),
    ...(canDelete ? [{ kind: "destructive" as const, label: "Remover turno", onSelect: () => setRemovingShift(true) }] : []),
  ];
  const describedBy = shift.readings.length === 0 || missing > 0 ? "readings-missing" : undefined;

  return (
    <div className="flex max-w-5xl flex-col">
      <PageHeader
        title={`${dryer} · ${PERIOD_LABELS[shift.period]}`}
        breadcrumb={<PageBreadcrumb trail={[{ label: "Turnos", href: SHIFTS_PATH }]} current={shiftTitle(shift)} />}
        description={formatCalendarDate(shift.date)}
        badges={inProgress ? <InProgressBadge /> : null}
        actions={menu.length > 0 ? <ActionsMenu label="Mais ações do turno" entries={menu} /> : null}
        primaryAction={
          canCreate ? (
            <Button asChild className="max-sm:h-11 max-sm:w-full">
              <Link href={newReadingHref(shift.id)}>{SHIFT_TEXTS.addReading}</Link>
            </Button>
          ) : null
        }
      />
      <p aria-live="polite" className="sr-only">
        {savedRow ? `Leitura das ${savedRow.slot.time} salva.` : ""}
      </p>
      <div aria-busy={fetching || undefined} className={cn("flex flex-col gap-8", fetching && "opacity-60")}>
        <div className="grid gap-8 md:grid-cols-2">
          <section aria-labelledby="shift-data" className="flex flex-col gap-3">
            <h2 id="shift-data" className="text-lg font-semibold">
              {SHIFT_TEXTS.data}
            </h2>
            <LabeledValueList>
              <LabeledValue label="Horário" value={shiftWindowText(shift)} />
              <LabeledValue label="Operador" value={shift.operator_name ?? <Muted>{REMOVED_PERSON}</Muted>} />
              <LabeledValue label="Ajudante" value={shift.helper_name} />
              <LabeledValue label="Grão" value={shift.product_name} />
              <LabeledValue label="Observações" value={shift.notes} />
            </LabeledValueList>
          </section>
          <section aria-labelledby="shift-averages" className="flex flex-col gap-3">
            <h2 id="shift-averages" className="text-lg font-semibold">
              {SHIFT_TEXTS.averages}
            </h2>
            <LabeledValueList>
              <LabeledValue label="Umidade de entrada" value={<AverageValue value={shift.avg_moisture_in} format={formatMoisture} />} />
              <LabeledValue label="Umidade de saída" value={<AverageValue value={shift.avg_moisture_out} format={formatMoisture} />} />
              <LabeledValue label="Pontos retirados" value={<AverageValue value={shift.points_removed} format={formatPoints} />} />
            </LabeledValueList>
          </section>
        </div>
        <section aria-labelledby="shift-readings" className="flex flex-col gap-3">
          <h2 id="shift-readings" className="text-lg font-semibold">
            {`Leituras (${shift.readings.length})`}
          </h2>
          {describedBy ? (
            <p id={describedBy} className="text-sm">
              {shift.readings.length === 0 ? SHIFT_TEXTS.firstReading : missingText(missing)}
            </p>
          ) : null}
          {isDesktop ? (
            <ReadingsTable
              shift={shift}
              rows={rows}
              names={names}
              canCreate={canCreate}
              canUpdate={canUpdate}
              entriesFor={entriesFor}
              focusRef={focusRef}
              focusId={focusId}
              describedBy={describedBy}
            />
          ) : (
            <ReadingsList
              shift={shift}
              rows={rows}
              names={names}
              canCreate={canCreate}
              canUpdate={canUpdate}
              entriesFor={entriesFor}
              focusRef={focusRef}
              focusId={focusId}
              upcoming={upcoming}
            />
          )}
        </section>
      </div>
      <ShiftEditDialog shift={shift} open={editing} onOpenChange={setEditing} onRefresh={refetch} />
      <RemoveShiftDialog shift={shift} open={removingShift} onOpenChange={setRemovingShift} onRemoved={() => router.push(SHIFTS_PATH)} />
      <RemoveReadingDialog
        shiftId={shift.id}
        reading={removingReading}
        open={confirmingReading}
        onOpenChange={setConfirmingReading}
        onConflict={refetch}
      />
    </div>
  );
}

export function ShiftPage({ id }: { id: string }) {
  const canRead = useCan("drying_shift:read");
  const shift = useShift(id);
  if (!canRead) return <ForbiddenState />;
  if (shift.data) return <ShiftSheet shift={shift.data} fetching={shift.isFetching} refetch={() => void shift.refetch()} />;
  if (isApiError(shift.error) && shift.error.status === 404) return <NotFoundState listName="turnos" listHref={SHIFTS_PATH} />;
  if (isApiError(shift.error) && shift.error.status === 403) return <ForbiddenState />;
  return (
    <div className="flex max-w-5xl flex-col">
      <PageHeader title="Turno de secagem" breadcrumb={<PageBreadcrumb trail={[{ label: "Turnos", href: SHIFTS_PATH }]} current="Turno" />} />
      {shift.error ? <ErrorAlert message={errorMessage(shift.error)} onRetry={() => void shift.refetch()} /> : <ShiftSkeleton />}
    </div>
  );
}
