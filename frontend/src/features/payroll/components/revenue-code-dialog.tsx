"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import type { FormEvent } from "react";
import { useForm } from "react-hook-form";

import { CANCEL_LABEL } from "@/components/shared/confirm-dialog";
import { Form } from "@/components/shared/form";
import { FormField } from "@/components/shared/form-field";
import { SubmitButton } from "@/components/shared/submit-button";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { notify } from "@/lib/notify";
import { useReturnFocus } from "@/lib/use-return-focus";

import { useRegisterRevenueCode } from "../api/guides";
import type { GuideComponent, RevenueCodeData } from "../api/types";
import { GUIDE_COMPONENTS, GUIDE_COMPONENT_LABELS } from "../lib/labels";
import {
  REVENUE_CODE_DESCRIPTION_MAX,
  REVENUE_CODE_MAX,
  revenueCodeSchema,
  type RevenueCodeInput,
  type RevenueCodeValues,
} from "../schemas/guide-schema";

export const REVENUE_CODE_TEXTS = {
  title: "Novo código de receita",
  body: "Copie o código e a descrição da guia. O sistema não sugere nenhum código.",
  code: "Código",
  description: "Descrição",
  component: "O que este código paga",
  componentHelp: "Funrural e outros impostos não entram no custo de pessoal.",
  choose: "Escolha",
  save: "Salvar código",
  saved: "Código salvo.",
};

const API_ERRORS: ApiErrorOptions<RevenueCodeInput> = {
  codes: { revenue_code_exists: "code" },
  fallback: "alert",
};

function stopOuterSubmit(event: FormEvent) {
  event.stopPropagation();
}

function RevenueCodeForm({ onSaved, onCancel }: { onSaved: (code: RevenueCodeData) => void; onCancel: () => void }) {
  const register = useRegisterRevenueCode();
  const form = useForm<RevenueCodeInput, unknown, RevenueCodeValues>({
    resolver: zodResolver(revenueCodeSchema),
    mode: "onTouched",
    defaultValues: { code: "", description: "", component: "" },
  });

  const onSubmit = async (values: RevenueCodeValues) => {
    const saved = await register.mutateAsync(values);
    notify.success(REVENUE_CODE_TEXTS.saved);
    onSaved(saved);
  };

  return (
    <Form form={form} onSubmit={onSubmit} apiErrors={API_ERRORS} warnOnLeave={false} className="gap-5">
      <FormField
        control={form.control}
        name="code"
        label={REVENUE_CODE_TEXTS.code}
        render={({ field, controlProps }) => (
          <Input {...controlProps} {...field} autoComplete="off" maxLength={REVENUE_CODE_MAX} className="w-40 tabular-nums" />
        )}
      />
      <FormField
        control={form.control}
        name="description"
        label={REVENUE_CODE_TEXTS.description}
        render={({ field, controlProps }) => (
          <Input {...controlProps} {...field} autoComplete="off" maxLength={REVENUE_CODE_DESCRIPTION_MAX} />
        )}
      />
      <FormField
        control={form.control}
        name="component"
        label={REVENUE_CODE_TEXTS.component}
        description={REVENUE_CODE_TEXTS.componentHelp}
        render={({ field, controlProps }) => (
          <Select value={field.value} onValueChange={field.onChange}>
            <SelectTrigger {...controlProps} ref={field.ref} className="w-full max-md:h-11">
              <SelectValue placeholder={REVENUE_CODE_TEXTS.choose}>
                {field.value ? GUIDE_COMPONENT_LABELS[field.value as GuideComponent] : null}
              </SelectValue>
            </SelectTrigger>
            <SelectContent position="popper" align="start">
              {GUIDE_COMPONENTS.map((component) => (
                <SelectItem key={component} value={component}>
                  {GUIDE_COMPONENT_LABELS[component]}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
        )}
      />
      <DialogFooter>
        <Button type="button" variant="outline" onClick={onCancel}>
          {CANCEL_LABEL}
        </Button>
        <SubmitButton pendingLabel="Salvando…">{REVENUE_CODE_TEXTS.save}</SubmitButton>
      </DialogFooter>
    </Form>
  );
}

export function RevenueCodeDialog({
  open,
  onOpenChange,
  onSaved,
}: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onSaved: (code: RevenueCodeData) => void;
}) {
  const returnFocus = useReturnFocus();
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent
        className="max-h-svh overflow-y-auto sm:max-w-md"
        onOpenAutoFocus={returnFocus.onOpenAutoFocus}
        onCloseAutoFocus={returnFocus.onCloseAutoFocus}
        onSubmit={stopOuterSubmit}
      >
        <DialogHeader>
          <DialogTitle>{REVENUE_CODE_TEXTS.title}</DialogTitle>
          <DialogDescription>{REVENUE_CODE_TEXTS.body}</DialogDescription>
        </DialogHeader>
        {open ? (
          <RevenueCodeForm
            onSaved={(saved) => {
              onSaved(saved);
              onOpenChange(false);
            }}
            onCancel={() => onOpenChange(false)}
          />
        ) : null}
      </DialogContent>
    </Dialog>
  );
}
