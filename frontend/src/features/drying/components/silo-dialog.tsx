"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useEffect, type FormEvent } from "react";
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

import { useRegisterSilo, useRenameSilo, type Silo } from "../api/dryers";
import { TEXT_MAX } from "../lib/labels";
import { requiredName } from "./dryer-dialog";

export const SILO_TEXTS = {
  createTitle: "Novo silo",
  description: "Use o nome que o silo tem na cerealista. Exemplo: Silo 3.",
  created: "Silo cadastrado.",
  saved: "Alterações salvas.",
  removed: "Silo removido.",
};

const siloSchema = z.object({ name: requiredName("Informe o nome do silo.") });

type SiloInput = z.input<typeof siloSchema>;
type SiloValues = z.output<typeof siloSchema>;

const API_ERRORS: ApiErrorOptions<SiloInput> = { codes: { silo_name_in_use: "name", conflict: "toast" } };

function SiloForm({ silo, onSaved, onCancel }: { silo: Silo | null; onSaved: (silo: Silo) => void; onCancel: () => void }) {
  const register = useRegisterSilo();
  const rename = useRenameSilo();
  const form = useForm<SiloInput, unknown, SiloValues>({
    resolver: zodResolver(siloSchema),
    mode: "onTouched",
    defaultValues: { name: silo?.name ?? "" },
  });

  useEffect(() => {
    form.setFocus("name");
  }, [form]);

  const onSubmit = async ({ name }: SiloValues) => {
    if (!silo) {
      const created = await register.mutateAsync(name);
      notify.success(SILO_TEXTS.created);
      onSaved(created);
      return;
    }
    const saved = name !== silo.name ? await rename.mutateAsync({ id: silo.id, name }) : silo;
    notify.success(SILO_TEXTS.saved);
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
      <DialogFooter>
        <Button type="button" variant="outline" onClick={onCancel} className="max-sm:h-11">
          {CANCEL_LABEL}
        </Button>
        <SubmitButton pendingLabel={silo ? "Salvando…" : "Cadastrando…"} className="max-sm:h-11">
          {silo ? "Salvar" : "Cadastrar silo"}
        </SubmitButton>
      </DialogFooter>
    </Form>
  );
}

export function SiloDialog({
  open,
  onOpenChange,
  silo = null,
  onSaved,
}: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  silo?: Silo | null;
  onSaved?: (silo: Silo) => void;
}) {
  const returnFocus = useReturnFocus();
  const close = () => onOpenChange(false);
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent
        className="sm:max-w-md"
        onOpenAutoFocus={returnFocus.onOpenAutoFocus}
        onCloseAutoFocus={returnFocus.onCloseAutoFocus}
        onSubmit={(event: FormEvent) => event.stopPropagation()}
      >
        <DialogHeader>
          <DialogTitle>{silo ? `Renomear o silo ${silo.name}` : SILO_TEXTS.createTitle}</DialogTitle>
          <DialogDescription>{SILO_TEXTS.description}</DialogDescription>
        </DialogHeader>
        {open ? (
          <SiloForm
            silo={silo}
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
