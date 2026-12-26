"use client";

import { useId, useState } from "react";

import { Button } from "@/components/ui/button";
import { Field, FieldDescription, FieldError, FieldLabel } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Switch } from "@/components/ui/switch";
import { cn } from "@/lib/utils";

import type { Align, TableColumn, TableLook } from "../../api/types";
import { COLUMN_WIDTH } from "../../lib/editor/schema";
import type { TableAt } from "../../lib/editor/tables";
import { Choices } from "./style-panel";

export const TABLE_TEXTS = {
  heading: "Tabela",
  look: "Aparência da tabela",
  looks: { lines: "Linhas", grid: "Grade", bands: "Faixas" } as Record<TableLook, string>,
  headerRow: "Primeira linha é cabeçalho",
  width: (n: number) => `Coluna ${n}: largura`,
  share: (percent: number) => `${percent}% da linha`,
  align: (n: number) => `Coluna ${n}: alinhamento`,
  aligns: { left: "Esquerda", center: "Centro", right: "Direita", justify: "Justificado" } as Record<Align, string>,
  widthError: `Use um número de ${COLUMN_WIDTH.min} a ${COLUMN_WIDTH.max}.`,
  widthHelp: "A largura é a parte de cada coluna. 1 e 2 dão um terço e dois terços.",
};

export type CardAction = { key: string; label: string; reason: string | null; disabled?: boolean; destructive?: boolean; wide?: boolean; onSelect: () => void };

export function CardActions({ actions, disabled }: { actions: readonly CardAction[]; disabled: boolean }) {
  const id = useId();
  const reasons = [...new Set(actions.flatMap((action) => action.reason ?? []))];
  return (
    <>
      <div className="grid grid-cols-2 gap-2">
        {actions.map((action) => (
          <Button
            key={action.key}
            type="button"
            variant="outline"
            size="sm"
            className={cn("h-auto min-h-8 whitespace-normal aria-disabled:opacity-50 max-md:min-h-11", (action.destructive || action.wide) && "col-span-2", action.destructive && "text-destructive")}
            disabled={disabled}
            aria-disabled={action.disabled || action.reason !== null || undefined}
            aria-describedby={action.reason ? `${id}-reasons` : undefined}
            onClick={() => !action.disabled && action.reason === null && action.onSelect()}
          >
            {action.label}
          </Button>
        ))}
      </div>
      <div id={`${id}-reasons`} className="flex flex-col gap-1 text-sm text-muted-foreground empty:hidden">
        {reasons.map((reason) => (
          <p key={reason}>{reason}</p>
        ))}
      </div>
    </>
  );
}

function ColumnFields({
  number,
  column,
  total,
  disabled,
  onChange,
}: {
  number: number;
  column: TableColumn;
  total: number;
  disabled: boolean;
  onChange: (change: Partial<TableColumn>, typing?: boolean) => void;
}) {
  const id = useId();
  const [typed, setTyped] = useState<string | null>(null);
  const valid = (text: string) => /^\d+$/.test(text) && Number(text) >= COLUMN_WIDTH.min && Number(text) <= COLUMN_WIDTH.max;
  const error = typed !== null && !valid(typed);
  return (
    <div className="flex flex-col gap-3">
      <Field data-invalid={error ? "true" : undefined}>
        <FieldLabel htmlFor={`${id}-width`}>{TABLE_TEXTS.width(number)}</FieldLabel>
        <div className="flex items-center gap-3">
          <Input
            id={`${id}-width`}
            data-path={`table.columns.${number - 1}.width`}
            inputMode="numeric"
            autoComplete="off"
            className="w-20 max-md:h-11"
            value={typed ?? String(column.width)}
            disabled={disabled}
            aria-invalid={error ? "true" : undefined}
            aria-describedby={`${id}-share`}
            onChange={(event) => {
              const text = event.target.value.trim();
              setTyped(text);
              if (valid(text)) onChange({ width: Number(text) }, true);
            }}
            onBlur={() => !error && setTyped(null)}
          />
          <span id={`${id}-share`} className="text-sm text-muted-foreground tabular-nums">
            {TABLE_TEXTS.share(Math.round((100 * column.width) / total))}
          </span>
        </div>
        {error ? <FieldError>{TABLE_TEXTS.widthError}</FieldError> : null}
      </Field>
      <Field>
        <FieldLabel htmlFor={`${id}-align`}>{TABLE_TEXTS.align(number)}</FieldLabel>
        <Select value={column.align} onValueChange={(align) => onChange({ align: align as Align })} disabled={disabled}>
          <SelectTrigger id={`${id}-align`} className="w-full max-md:h-11">
            <SelectValue />
          </SelectTrigger>
          <SelectContent>
            {(["left", "center", "right", ...(column.align === "justify" ? ["justify" as const] : [])] as const).map((align) => (
              <SelectItem key={align} value={align}>
                {TABLE_TEXTS.aligns[align]}
              </SelectItem>
            ))}
          </SelectContent>
        </Select>
      </Field>
    </div>
  );
}

export function TableCard({
  table,
  actions,
  disabled,
  onTable,
  onColumn,
}: {
  table: TableAt;
  actions: readonly CardAction[];
  disabled: boolean;
  onTable: (change: { look?: TableLook; header_row?: boolean }) => void;
  onColumn: (column: number, change: Partial<TableColumn>, typing?: boolean) => void;
}) {
  const id = useId();
  const total = table.columns.reduce((sum, column) => sum + column.width, 0);
  return (
    <section aria-labelledby={`${id}-heading`} className="flex flex-col gap-4 rounded-md border p-3">
      <h3 id={`${id}-heading`} className="font-semibold">
        {TABLE_TEXTS.heading}
      </h3>
      <Choices<TableLook> legend={TABLE_TEXTS.look} value={table.look} labels={TABLE_TEXTS.looks} disabled={disabled} onChange={(look) => onTable({ look })} />
      <Field orientation="horizontal">
        <Switch id={`${id}-header`} checked={table.headerRow} disabled={disabled} onCheckedChange={(header_row) => onTable({ header_row })} data-card-first="" />
        <FieldLabel htmlFor={`${id}-header`}>{TABLE_TEXTS.headerRow}</FieldLabel>
      </Field>
      <CardActions actions={actions} disabled={disabled} />
      {table.columns.map((column, index) => (
        <ColumnFields
          key={`${table.pos}-${table.columns.length}-${index}`}
          number={index + 1}
          column={column}
          total={total}
          disabled={disabled}
          onChange={(change, typing) => onColumn(index, change, typing)}
        />
      ))}
      <FieldDescription>{TABLE_TEXTS.widthHelp}</FieldDescription>
    </section>
  );
}
