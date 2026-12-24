"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useEffect, type FormEvent } from "react";
import { useForm, useWatch } from "react-hook-form";

import { CANCEL_LABEL } from "@/components/shared/confirm-dialog";
import { Form } from "@/components/shared/form";
import { FormField } from "@/components/shared/form-field";
import { NumberTextInput } from "@/components/shared/number-text-input";
import { SubmitButton } from "@/components/shared/submit-button";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Switch } from "@/components/ui/switch";
import { useReturnFocus } from "@/lib/use-return-focus";

import type { DocumentLimits, FreeField, FreeFieldType } from "../../api/types";
import {
  FREE_FIELD_TYPES,
  freeFieldDefaults,
  freeFieldSchema,
  toFreeField,
  type FreeFieldInput,
  type FreeFieldValues,
} from "../../schemas/free-field";

export const FREE_FIELD_DIALOG_TEXTS = {
  newTitle: "Novo campo livre",
  editTitle: "Editar campo livre",
  description: "Use campos livres para o que muda a cada documento e não está no cadastro, como o local de entrega.",
  label: "Rótulo",
  type: "Tipo",
  types: {
    short_text: "Texto curto",
    long_text: "Texto longo",
    number: "Número",
    money: "Valor em R$",
    date: "Data",
  } as Record<FreeFieldType, string>,
  maxChars: "Limite de caracteres",
  decimals: "Casas decimais",
  longHelper: "Aceita quebras de linha, até 1.000 caracteres.",
  moneyHelper: "Valor em reais, de R$ 0,00 a R$ 100.000.000.000,00.",
  dateHelper: "Sai como dd/mm/aaaa.",
  required: "Obrigatório para emitir",
  requiredHelper: "O documento só sai se este campo estiver preenchido.",
  create: "Criar campo",
  createInsert: "Criar e inserir no texto",
  save: "Salvar",
  creating: "Criando…",
  saving: "Salvando…",
};

export type FreeFieldDialogMode = "create" | "create-insert" | "edit";

function FreeFieldForm({
  field,
  mode,
  limits,
  others,
  newId,
  onSave,
  onCancel,
}: {
  field: FreeField | null;
  mode: FreeFieldDialogMode;
  limits: DocumentLimits;
  others: readonly FreeField[];
  newId: () => string;
  onSave: (field: FreeField) => void;
  onCancel: () => void;
}) {
  const form = useForm<FreeFieldInput, unknown, FreeFieldValues>({
    resolver: zodResolver(freeFieldSchema(limits, others)),
    mode: "onTouched",
    defaultValues: freeFieldDefaults(field, limits),
  });
  const type = useWatch({ control: form.control, name: "type" });
  const labelValue = useWatch({ control: form.control, name: "label" });
  const labelLength = Array.from(labelValue ?? "").length;

  useEffect(() => {
    form.setFocus("label");
  }, [form]);

  const helper =
    type === "long_text"
      ? FREE_FIELD_DIALOG_TEXTS.longHelper
      : type === "money"
        ? FREE_FIELD_DIALOG_TEXTS.moneyHelper
        : type === "date"
          ? FREE_FIELD_DIALOG_TEXTS.dateHelper
          : undefined;

  return (
    <Form
      form={form}
      warnOnLeave={false}
      className="gap-4"
      onSubmit={(values) => onSave(toFreeField(field?.id ?? newId(), values, limits))}
    >
      <FormField
        control={form.control}
        name="label"
        label={FREE_FIELD_DIALOG_TEXTS.label}
        note={labelLength >= limits.free_field_label - 8 ? `${labelLength}/${limits.free_field_label}` : undefined}
        render={({ field: input, controlProps }) => <Input {...controlProps} {...input} autoComplete="off" className="max-sm:h-11" />}
      />
      <FormField
        control={form.control}
        name="type"
        label={FREE_FIELD_DIALOG_TEXTS.type}
        description={helper}
        render={({ field: input, controlProps }) => (
          <Select value={input.value} onValueChange={(value) => input.onChange(value)}>
            <SelectTrigger {...controlProps} onBlur={input.onBlur} className="w-full max-sm:h-11">
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              {FREE_FIELD_TYPES.map((each) => (
                <SelectItem key={each} value={each}>
                  {FREE_FIELD_DIALOG_TEXTS.types[each]}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
        )}
      />
      {type === "short_text" ? (
        <FormField
          control={form.control}
          name="maxChars"
          label={FREE_FIELD_DIALOG_TEXTS.maxChars}
          render={({ field: input, controlProps }) => (
            <NumberTextInput
              {...controlProps}
              {...input}
              inputMode="numeric"
              sanitize={(text) => text.replace(/\D/g, "")}
              className="w-28 max-sm:h-11"
            />
          )}
        />
      ) : null}
      {type === "number" ? (
        <FormField
          control={form.control}
          name="decimals"
          label={FREE_FIELD_DIALOG_TEXTS.decimals}
          render={({ field: input, controlProps }) => (
            <Select value={input.value} onValueChange={(value) => input.onChange(value)}>
              <SelectTrigger {...controlProps} className="w-28 max-sm:h-11">
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                {Array.from({ length: limits.number.max_decimals + 1 }, (_, index) => String(index)).map((value) => (
                  <SelectItem key={value} value={value}>
                    {value}
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
          )}
        />
      ) : null}
      <FormField
        control={form.control}
        name="required"
        label={FREE_FIELD_DIALOG_TEXTS.required}
        description={FREE_FIELD_DIALOG_TEXTS.requiredHelper}
        render={({ field: input, controlProps }) => (
          <Switch {...controlProps} checked={input.value} onCheckedChange={input.onChange} onBlur={input.onBlur} />
        )}
      />
      <DialogFooter>
        <Button type="button" variant="outline" onClick={onCancel} className="max-sm:h-11">
          {CANCEL_LABEL}
        </Button>
        <SubmitButton pendingLabel={mode === "edit" ? FREE_FIELD_DIALOG_TEXTS.saving : FREE_FIELD_DIALOG_TEXTS.creating} className="max-sm:h-11">
          {mode === "edit" ? FREE_FIELD_DIALOG_TEXTS.save : mode === "create-insert" ? FREE_FIELD_DIALOG_TEXTS.createInsert : FREE_FIELD_DIALOG_TEXTS.create}
        </SubmitButton>
      </DialogFooter>
    </Form>
  );
}

export function FreeFieldDialog({
  open,
  onOpenChange,
  field,
  mode,
  limits,
  freeFields,
  newId,
  onSave,
  onCloseAutoFocus,
}: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  field: FreeField | null;
  mode: FreeFieldDialogMode;
  limits: DocumentLimits;
  freeFields: readonly FreeField[];
  newId: () => string;
  onSave: (field: FreeField) => void;
  onCloseAutoFocus?: (event: Event) => void;
}) {
  const returnFocus = useReturnFocus(onCloseAutoFocus);
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent
        className="sm:max-w-md"
        onOpenAutoFocus={returnFocus.onOpenAutoFocus}
        onCloseAutoFocus={returnFocus.onCloseAutoFocus}
        onSubmit={(event: FormEvent) => event.stopPropagation()}
      >
        <DialogHeader>
          <DialogTitle>{mode === "edit" ? FREE_FIELD_DIALOG_TEXTS.editTitle : FREE_FIELD_DIALOG_TEXTS.newTitle}</DialogTitle>
          <DialogDescription className="sr-only">{FREE_FIELD_DIALOG_TEXTS.description}</DialogDescription>
        </DialogHeader>
        {open ? (
          <FreeFieldForm
            field={field}
            mode={mode}
            limits={limits}
            others={freeFields.filter((each) => each.id !== field?.id)}
            newId={newId}
            onCancel={() => onOpenChange(false)}
            onSave={(saved) => {
              onSave(saved);
              onOpenChange(false);
            }}
          />
        ) : null}
      </DialogContent>
    </Dialog>
  );
}
