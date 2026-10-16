"use client";

import { useId, useState, type ReactNode } from "react";

import { LabeledValue, LabeledValueList } from "@/components/shared/labeled-value";
import { Checkbox } from "@/components/ui/checkbox";
import { Label } from "@/components/ui/label";
import {
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from "@/components/ui/table";
import { useMediaQuery } from "@/lib/use-media-query";
import { cn } from "@/lib/utils";

import { diffRows, flattenState, shownFieldsText, type DiffRow } from "../lib/audit-fields";
import { FieldName, FieldValue } from "./field-value";

export const CHANGED_TITLE = "O que mudou";
export const SHOW_UNCHANGED_LABEL = "Mostrar o que não mudou";
export const NOTHING_CHANGED_TEXT = "Nenhum campo mudou.";
export const NOT_KEPT_TEXT = "Os dados desta alteração não são mais guardados.";

type Column = { key: "before" | "after"; label: string };

const DIFF_COLUMNS: readonly Column[] = [
  { key: "before", label: "Antes" },
  { key: "after", label: "Depois" },
];

function FieldsTable({
  caption,
  rows,
  columns,
}: {
  caption: string;
  rows: readonly DiffRow[];
  columns: readonly Column[];
}) {
  const isDesktop = useMediaQuery("(min-width: 768px)", true);

  if (!isDesktop) {
    return (
      <ul aria-label={caption} className="flex flex-col gap-3">
        {rows.map((row) => (
          <li
            key={row.id}
            className={cn("rounded-lg border p-4", !row.changed && "text-muted-foreground")}
          >
            <h3 className="mb-3 text-base font-semibold break-words">
              <FieldName path={row.path} />
            </h3>
            <LabeledValueList>
              {columns.map((column) => (
                <LabeledValue
                  key={column.key}
                  label={column.label}
                  value={<FieldValue path={row.path} value={row[column.key]} />}
                />
              ))}
            </LabeledValueList>
          </li>
        ))}
      </ul>
    );
  }

  return (
    <div className="rounded-lg border">
      <Table className="table-fixed">
        <caption className="sr-only">{caption}</caption>
        <TableHeader>
          <TableRow className="hover:bg-transparent">
            <TableHead scope="col" className="w-1/3 bg-muted px-3 first:rounded-tl-lg">
              Campo
            </TableHead>
            {columns.map((column) => (
              <TableHead key={column.key} scope="col" className="bg-muted px-3 last:rounded-tr-lg">
                {column.label}
              </TableHead>
            ))}
          </TableRow>
        </TableHeader>
        <TableBody>
          {rows.map((row) => (
            <TableRow
              key={row.id}
              className={cn("hover:bg-accent", !row.changed && "text-muted-foreground")}
            >
              <TableHead
                scope="row"
                className="h-auto px-3 py-2 align-top font-medium whitespace-normal break-words"
              >
                <FieldName path={row.path} />
              </TableHead>
              {columns.map((column) => (
                <TableCell key={column.key} className="px-3 py-2 align-top whitespace-normal break-words">
                  <FieldValue path={row.path} value={row[column.key]} />
                </TableCell>
              ))}
            </TableRow>
          ))}
        </TableBody>
      </Table>
    </div>
  );
}

function Section({
  id,
  title,
  action,
  children,
}: {
  id: string;
  title: string;
  action?: ReactNode;
  children: ReactNode;
}) {
  return (
    <section aria-labelledby={id} className="flex flex-col gap-4">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <h2 id={id} className="text-lg font-semibold tracking-tight">
          {title}
        </h2>
        {action}
      </div>
      {children}
    </section>
  );
}

function DiffSection({ before, after }: { before: unknown; after: unknown }) {
  const headingId = useId();
  const checkboxId = useId();
  const [showAll, setShowAll] = useState(false);
  const [toggled, setToggled] = useState(false);
  const rows = diffRows(before, after);
  const shown = showAll ? rows : rows.filter((row) => row.changed);
  const anyChanged = rows.some((row) => row.changed);

  const toggle = (
    <div className="flex items-center gap-3 max-md:min-h-11">
      <Checkbox
        id={checkboxId}
        checked={showAll}
        onCheckedChange={(checked) => {
          setShowAll(checked === true);
          setToggled(true);
        }}
      />
      <Label htmlFor={checkboxId}>{SHOW_UNCHANGED_LABEL}</Label>
    </div>
  );

  return (
    <Section id={headingId} title={CHANGED_TITLE} action={toggle}>
      <p aria-live="polite" className="sr-only">
        {toggled ? shownFieldsText(shown.length) : ""}
      </p>
      {anyChanged ? null : <p>{NOTHING_CHANGED_TEXT}</p>}
      {shown.length > 0 ? <FieldsTable caption={CHANGED_TITLE} rows={shown} columns={DIFF_COLUMNS} /> : null}
    </Section>
  );
}

function StateSection({ title, state }: { title: string; state: unknown }) {
  const headingId = useId();
  const rows: DiffRow[] = flattenState(state).map((entry) => ({
    id: entry.id,
    path: entry.path,
    before: entry.value,
    after: entry.value,
    changed: true,
  }));
  return (
    <Section id={headingId} title={title}>
      <FieldsTable caption={title} rows={rows} columns={[{ key: "after", label: "Valor" }]} />
    </Section>
  );
}

export function ChangeDiff({ before, after }: { before: unknown; after: unknown }) {
  const headingId = useId();
  if (before !== null && after !== null) return <DiffSection before={before} after={after} />;
  if (after !== null) return <StateSection title="Dados cadastrados" state={after} />;
  if (before !== null) return <StateSection title="Dados apagados" state={before} />;
  return (
    <Section id={headingId} title={CHANGED_TITLE}>
      <p>{NOT_KEPT_TEXT}</p>
    </Section>
  );
}
