"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import type { FormEvent } from "react";
import { useForm } from "react-hook-form";
import { z } from "zod";

import { CANCEL_LABEL } from "@/components/shared/confirm-dialog";
import { Form } from "@/components/shared/form";
import { FormField } from "@/components/shared/form-field";
import { NumberTextInput } from "@/components/shared/number-text-input";
import { SubmitButton } from "@/components/shared/submit-button";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Sheet, SheetContent, SheetDescription, SheetHeader, SheetTitle } from "@/components/ui/sheet";
import { Switch } from "@/components/ui/switch";
import { useReturnFocus } from "@/lib/use-return-focus";

import type { TableLimits } from "../../api/types";
import { sizeProblem } from "../../lib/editor/tables";
import { TABLE_TEXTS } from "./table-card";

export const INSERT_TABLE_TEXTS = {
  title: "Inserir tabela",
  description: "Escolha o tamanho da tabela.",
  columns: "Colunas",
  rows: "Linhas",
  columnsError: (max: number) => `Use de 1 a ${max} colunas.`,
  rowsError: (max: number) => `Use de 1 a ${max} linhas.`,
  insert: "Inserir",
  inserting: "Inserindo…",
};

export type NewTable = { columns: number; rows: number; headerRow: boolean };

function count(max: number, message: string) {
  return z.string().refine((text) => /^\d+$/.test(text) && Number(text) >= 1 && Number(text) <= max, message);
}

function tableSchema(limits: TableLimits, otherCells: number) {
  return z
    .object({
      columns: count(limits.table_columns, INSERT_TABLE_TEXTS.columnsError(limits.table_columns)),
      rows: count(limits.table_rows, INSERT_TABLE_TEXTS.rowsError(limits.table_rows)),
      headerRow: z.boolean(),
    })
    .superRefine((value, context) => {
      const problem = sizeProblem(Number(value.columns), Number(value.rows), otherCells, limits);
      if (problem) context.addIssue({ code: "custom", path: ["rows"], message: problem });
    });
}

function InsertTableForm({
  limits,
  otherCells,
  onCancel,
  onInsert,
}: {
  limits: TableLimits;
  otherCells: number;
  onCancel: () => void;
  onInsert: (table: NewTable) => void;
}) {
  const form = useForm({
    resolver: zodResolver(tableSchema(limits, otherCells)),
    mode: "onTouched",
    defaultValues: { columns: "2", rows: "3", headerRow: true },
  });
  return (
    <Form
      form={form}
      warnOnLeave={false}
      className="gap-4"
      onSubmit={(values) => onInsert({ columns: Number(values.columns), rows: Number(values.rows), headerRow: values.headerRow })}
    >
      {(["columns", "rows"] as const).map((name) => (
        <FormField
          key={name}
          control={form.control}
          name={name}
          label={INSERT_TABLE_TEXTS[name]}
          render={({ field, controlProps }) => (
            <NumberTextInput {...controlProps} {...field} inputMode="numeric" sanitize={(text) => text.replace(/\D/g, "")} className="w-28 max-md:h-11" />
          )}
        />
      ))}
      <FormField
        control={form.control}
        name="headerRow"
        label={TABLE_TEXTS.headerRow}
        render={({ field, controlProps }) => <Switch {...controlProps} checked={field.value} onCheckedChange={field.onChange} onBlur={field.onBlur} />}
      />
      <DialogFooter>
        <Button type="button" variant="outline" className="max-md:h-11" onClick={onCancel}>
          {CANCEL_LABEL}
        </Button>
        <SubmitButton pendingLabel={INSERT_TABLE_TEXTS.inserting} className="max-md:h-11">
          {INSERT_TABLE_TEXTS.insert}
        </SubmitButton>
      </DialogFooter>
    </Form>
  );
}

export function InsertTableDialog({
  open,
  phone,
  limits,
  otherCells,
  onOpenChange,
  onInsert,
  onCloseAutoFocus,
}: {
  open: boolean;
  phone: boolean;
  limits: TableLimits;
  otherCells: number;
  onOpenChange: (open: boolean) => void;
  onInsert: (table: NewTable) => void;
  onCloseAutoFocus: (event: Event) => void;
}) {
  const form = <InsertTableForm limits={limits} otherCells={otherCells} onCancel={() => onOpenChange(false)} onInsert={onInsert} />;
  const returnFocus = useReturnFocus(onCloseAutoFocus);
  const content = { ...returnFocus, onSubmit: (event: FormEvent) => event.stopPropagation() };
  return phone ? (
    <Sheet open={open} onOpenChange={onOpenChange}>
      <SheetContent {...content} side="bottom" className="max-h-[85dvh] overflow-y-auto">
        <SheetHeader>
          <SheetTitle>{INSERT_TABLE_TEXTS.title}</SheetTitle>
          <SheetDescription>{INSERT_TABLE_TEXTS.description}</SheetDescription>
        </SheetHeader>
        <div className="px-4 pb-4">{form}</div>
      </SheetContent>
    </Sheet>
  ) : (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent {...content} className="sm:max-w-md">
        <DialogHeader>
          <DialogTitle>{INSERT_TABLE_TEXTS.title}</DialogTitle>
          <DialogDescription>{INSERT_TABLE_TEXTS.description}</DialogDescription>
        </DialogHeader>
        {form}
      </DialogContent>
    </Dialog>
  );
}
