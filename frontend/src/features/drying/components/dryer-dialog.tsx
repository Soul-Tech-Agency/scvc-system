"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useEffect, useId, type FormEvent } from "react";
import { useForm } from "react-hook-form";
import { z } from "zod";

import { CANCEL_LABEL } from "@/components/shared/confirm-dialog";
import { Form } from "@/components/shared/form";
import { FormField } from "@/components/shared/form-field";
import { SubmitButton } from "@/components/shared/submit-button";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { notify } from "@/lib/notify";
import { useReturnFocus } from "@/lib/use-return-focus";

import { useRegisterDryer, useUpdateDryer, type Dryer, type UpdateDryerBody } from "../api/dryers";
import { DEFAULT_TEMPERATURE_NAMES, TEXT_MAX, temperatureNames } from "../lib/labels";

export const TOO_LONG = "Use no máximo 200 caracteres.";

export const DRYER_TEXTS = {
  createTitle: "Novo secador",
  description: "Dê um nome ao secador e diga como a ficha chama as três temperaturas.",
  legend: "Nomes das temperaturas",
  help: "Como cada medida aparece na ficha. Exemplo: Entrada do ar, Massa, Saída.",
  renameNote: "Mudar um nome muda também as fichas antigas deste secador.",
  created: "Secador cadastrado.",
  saved: "Alterações salvas.",
  removed: "Secador removido.",
};

export function requiredName(message: string) {
  return z.string().transform((raw, context) => {
    const value = raw.trim();
    if (value === "") {
      context.addIssue({ code: "custom", message, input: raw });
      return z.NEVER;
    }
    if ([...value].length > TEXT_MAX) {
      context.addIssue({ code: "custom", message: TOO_LONG, input: raw });
      return z.NEVER;
    }
    return value;
  });
}

const dryerSchema = z.object({
  name: requiredName("Informe o nome do secador."),
  t1: requiredName("Informe o nome da temperatura 1."),
  t2: requiredName("Informe o nome da temperatura 2."),
  t3: requiredName("Informe o nome da temperatura 3."),
});

type DryerInput = z.input<typeof dryerSchema>;
type DryerValues = z.output<typeof dryerSchema>;

const API_ERRORS: ApiErrorOptions<DryerInput> = {
  codes: { dryer_name_in_use: "name", conflict: "toast" },
  fields: { temperature_names: "t1" },
};

const TEMPERATURES = ["t1", "t2", "t3"] as const;

function DryerForm({ dryer, onSaved, onCancel }: { dryer: Dryer | null; onSaved: (dryer: Dryer) => void; onCancel: () => void }) {
  const register = useRegisterDryer();
  const update = useUpdateDryer();
  const helpId = useId();
  const names = dryer ? temperatureNames(dryer.temperature_names) : DEFAULT_TEMPERATURE_NAMES;
  const form = useForm<DryerInput, unknown, DryerValues>({
    resolver: zodResolver(dryerSchema),
    mode: "onTouched",
    defaultValues: { name: dryer?.name ?? "", t1: names[0], t2: names[1], t3: names[2] },
  });

  useEffect(() => {
    form.setFocus("name");
  }, [form]);

  const onSubmit = async ({ name, t1, t2, t3 }: DryerValues) => {
    const temperature_names = [t1, t2, t3];
    if (!dryer) {
      const created = await register.mutateAsync({ name, temperature_names });
      notify.success(DRYER_TEXTS.created);
      onSaved(created);
      return;
    }
    const body: UpdateDryerBody = {
      ...(name !== dryer.name ? { name } : {}),
      ...(temperature_names.some((value, index) => value !== names[index]) ? { temperature_names } : {}),
    };
    const saved = Object.keys(body).length > 0 ? await update.mutateAsync({ id: dryer.id, body }) : dryer;
    notify.success(DRYER_TEXTS.saved);
    onSaved(saved);
  };

  return (
    <Form form={form} onSubmit={onSubmit} apiErrors={API_ERRORS} warnOnLeave={false} className="gap-4">
      <FormField
        control={form.control}
        name="name"
        label="Nome"
        render={({ field, controlProps }) => <Input {...controlProps} {...field} autoComplete="off" maxLength={TEXT_MAX} className="max-sm:h-11" />}
      />
      <fieldset aria-describedby={helpId} className="flex flex-col gap-3">
        <legend className="mb-2 text-sm font-medium">{DRYER_TEXTS.legend}</legend>
        {TEMPERATURES.map((key, index) => (
          <FormField
            key={key}
            control={form.control}
            name={key}
            label={`Nome da temperatura ${index + 1}`}
            render={({ field, controlProps }) => <Input {...controlProps} {...field} autoComplete="off" maxLength={TEXT_MAX} className="max-sm:h-11" />}
          />
        ))}
        <p id={helpId} className="text-sm text-muted-foreground">
          {DRYER_TEXTS.help}
          {dryer ? <span className="mt-1 block">{DRYER_TEXTS.renameNote}</span> : null}
        </p>
      </fieldset>
      <DialogFooter>
        <Button type="button" variant="outline" onClick={onCancel} className="max-sm:h-11">
          {CANCEL_LABEL}
        </Button>
        <SubmitButton pendingLabel={dryer ? "Salvando…" : "Cadastrando…"} className="max-sm:h-11">
          {dryer ? "Salvar" : "Cadastrar secador"}
        </SubmitButton>
      </DialogFooter>
    </Form>
  );
}

export function DryerDialog({
  open,
  onOpenChange,
  dryer = null,
  onSaved,
}: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  dryer?: Dryer | null;
  onSaved?: (dryer: Dryer) => void;
}) {
  const returnFocus = useReturnFocus();
  const close = () => onOpenChange(false);
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent
        className="sm:max-w-lg"
        onOpenAutoFocus={returnFocus.onOpenAutoFocus}
        onCloseAutoFocus={returnFocus.onCloseAutoFocus}
        onSubmit={(event: FormEvent) => event.stopPropagation()}
      >
        <DialogHeader>
          <DialogTitle>{dryer ? `Editar o secador ${dryer.name}` : DRYER_TEXTS.createTitle}</DialogTitle>
          <DialogDescription>{DRYER_TEXTS.description}</DialogDescription>
        </DialogHeader>
        {open ? (
          <DryerForm
            dryer={dryer}
            onCancel={close}
            onSaved={(saved) => {
              close();
              onSaved?.(saved);
            }}
          />
        ) : null}
      </DialogContent>
    </Dialog>
  );
}
