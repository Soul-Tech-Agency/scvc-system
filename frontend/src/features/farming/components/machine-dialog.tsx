"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useEffect } from "react";
import { useForm } from "react-hook-form";

import { CANCEL_LABEL } from "@/components/shared/confirm-dialog";
import { Form } from "@/components/shared/form";
import { FormField } from "@/components/shared/form-field";
import { SubmitButton } from "@/components/shared/submit-button";
import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { NAME_MAX_LENGTH } from "@/lib/form-schemas";
import { notify } from "@/lib/notify";
import { useReturnFocus } from "@/lib/use-return-focus";

import { useRegisterMachine, useUpdateMachine, type Machine } from "../api/machines";
import { MACHINE_KINDS, MACHINE_KIND_LABELS } from "../lib/labels";
import { machineSchema, type MachineInput, type MachineValues } from "../schemas/machine-schema";

export const MACHINE_DIALOG_TEXTS = {
  description: "Use o nome que vocês usam no dia a dia. Exemplo: Trator azul.",
  createTitle: "Nova máquina",
  create: "Cadastrar máquina",
  created: "Máquina cadastrada.",
  saved: "Alterações salvas.",
  kindPlaceholder: "Escolha o tipo",
  identification: "Placa ou número de série",
};

const API_ERRORS: ApiErrorOptions<MachineInput> = { codes: { machine_name_in_use: "name" } };

function MachineForm({ machine, onClose }: { machine: Machine | null; onClose: () => void }) {
  const register = useRegisterMachine();
  const update = useUpdateMachine();
  const form = useForm<MachineInput, unknown, MachineValues>({
    resolver: zodResolver(machineSchema),
    mode: "onTouched",
    defaultValues: {
      name: machine?.name ?? "",
      kind: machine?.kind ?? "",
      identification: machine?.identification ?? "",
    },
  });

  useEffect(() => {
    form.setFocus("name");
  }, [form]);

  const onSubmit = async (values: MachineValues) => {
    if (machine) {
      await update.mutateAsync({ id: machine.id, body: values });
      notify.success(MACHINE_DIALOG_TEXTS.saved);
    } else {
      await register.mutateAsync(values);
      notify.success(MACHINE_DIALOG_TEXTS.created);
    }
    onClose();
  };

  return (
    <Form form={form} onSubmit={onSubmit} apiErrors={API_ERRORS} warnOnLeave={false} className="gap-4">
      <FormField
        control={form.control}
        name="name"
        label="Nome"
        render={({ field, controlProps }) => (
          <Input {...controlProps} {...field} autoComplete="off" maxLength={NAME_MAX_LENGTH} />
        )}
      />
      <FormField
        control={form.control}
        name="kind"
        label="Tipo"
        render={({ field, controlProps }) => (
          <Select value={field.value} onValueChange={field.onChange}>
            <SelectTrigger {...controlProps} ref={field.ref} className="w-full max-md:h-11">
              <SelectValue placeholder={MACHINE_DIALOG_TEXTS.kindPlaceholder} />
            </SelectTrigger>
            <SelectContent>
              {MACHINE_KINDS.map((kind) => (
                <SelectItem key={kind} value={kind}>
                  {MACHINE_KIND_LABELS[kind]}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
        )}
      />
      <FormField
        control={form.control}
        name="identification"
        label={MACHINE_DIALOG_TEXTS.identification}
        optional
        render={({ field, controlProps }) => (
          <Input {...controlProps} {...field} autoComplete="off" maxLength={NAME_MAX_LENGTH} />
        )}
      />
      <DialogFooter>
        <Button type="button" variant="outline" onClick={onClose}>
          {CANCEL_LABEL}
        </Button>
        <SubmitButton pendingLabel={machine ? "Salvando…" : "Cadastrando…"}>
          {machine ? "Salvar" : MACHINE_DIALOG_TEXTS.create}
        </SubmitButton>
      </DialogFooter>
    </Form>
  );
}

export function MachineDialog({
  open,
  machine,
  onOpenChange,
}: {
  open: boolean;
  machine: Machine | null;
  onOpenChange: (open: boolean) => void;
}) {
  const returnFocus = useReturnFocus();
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent
        className="sm:max-w-md"
        onOpenAutoFocus={returnFocus.onOpenAutoFocus}
        onCloseAutoFocus={returnFocus.onCloseAutoFocus}
      >
        <DialogHeader>
          <DialogTitle>{machine ? `Editar a máquina ${machine.name}` : MACHINE_DIALOG_TEXTS.createTitle}</DialogTitle>
          <DialogDescription>{MACHINE_DIALOG_TEXTS.description}</DialogDescription>
        </DialogHeader>
        {open ? <MachineForm machine={machine} onClose={() => onOpenChange(false)} /> : null}
      </DialogContent>
    </Dialog>
  );
}
