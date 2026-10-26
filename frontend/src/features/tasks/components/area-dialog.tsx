"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useEffect, type FormEvent } from "react";
import { useForm } from "react-hook-form";

import { CANCEL_LABEL, ConfirmDialog } from "@/components/shared/confirm-dialog";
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
import type { ApiErrorOptions } from "@/lib/form-errors";
import { notify } from "@/lib/notify";
import { useReturnFocus } from "@/lib/use-return-focus";

import { useRegisterArea, useRemoveArea, useRemoveSector, useRenameArea, type Area, type Sector } from "../api/areas";
import { TEXT_MAX } from "../lib/labels";
import { areaNameSchema, type AreaNameInput, type AreaNameValues } from "../schemas/sector-schema";

export const AREA_TEXTS = {
  createTitle: "Nova área",
  description: "Um grupo de setores, como Barracão ou Silos e Armazenagem.",
  created: "Área cadastrada.",
  saved: "Alterações salvas.",
  removed: "Área removida.",
  sectorRemoved: "Setor removido.",
  inUseHint: "Remova os setores da área ou mude-os para outra área e tente de novo.",
};

const API_ERRORS: ApiErrorOptions<AreaNameInput> = { codes: { area_name_in_use: "name" } };

function AreaForm({ area, onSaved, onCancel }: { area: Area | null; onSaved: () => void; onCancel: () => void }) {
  const register = useRegisterArea();
  const rename = useRenameArea();
  const form = useForm<AreaNameInput, unknown, AreaNameValues>({
    resolver: zodResolver(areaNameSchema),
    mode: "onTouched",
    defaultValues: { name: area?.name ?? "" },
  });

  useEffect(() => {
    form.setFocus("name");
  }, [form]);

  const onSubmit = async ({ name }: AreaNameValues) => {
    if (area) {
      if (name !== area.name) await rename.mutateAsync({ id: area.id, name });
      notify.success(AREA_TEXTS.saved);
    } else {
      await register.mutateAsync(name);
      notify.success(AREA_TEXTS.created);
    }
    onSaved();
  };

  return (
    <Form form={form} onSubmit={onSubmit} apiErrors={API_ERRORS} warnOnLeave={false} className="gap-4">
      <FormField
        control={form.control}
        name="name"
        label="Nome"
        render={({ field, controlProps }) => (
          <Input {...controlProps} {...field} autoComplete="off" maxLength={TEXT_MAX} />
        )}
      />
      <DialogFooter>
        <Button type="button" variant="outline" onClick={onCancel} className="max-sm:h-11">
          {CANCEL_LABEL}
        </Button>
        <SubmitButton pendingLabel={area ? "Salvando…" : "Cadastrando…"} className="max-sm:h-11">
          {area ? "Salvar" : "Cadastrar área"}
        </SubmitButton>
      </DialogFooter>
    </Form>
  );
}

export function AreaDialog({
  open,
  onOpenChange,
  area = null,
}: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  area?: Area | null;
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
          <DialogTitle>{area ? `Renomear a área ${area.name}` : AREA_TEXTS.createTitle}</DialogTitle>
          <DialogDescription>{AREA_TEXTS.description}</DialogDescription>
        </DialogHeader>
        {open ? <AreaForm area={area} onSaved={close} onCancel={close} /> : null}
      </DialogContent>
    </Dialog>
  );
}

export function RemoveAreaDialog({
  area,
  open,
  onOpenChange,
  onRemoved,
  onCloseAutoFocus,
}: {
  area: Area | null;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onRemoved: () => void;
  onCloseAutoFocus?: (event: Event) => void;
}) {
  const remove = useRemoveArea();
  return (
    <ConfirmDialog
      open={open}
      onOpenChange={onOpenChange}
      title={`Remover a área ${area?.name ?? ""}?`}
      description="Ela sai das listas. As tarefas e as rotinas que a usam continuam com o nome dela. Esta ação não pode ser desfeita."
      confirmLabel="Remover"
      pendingLabel="Removendo…"
      blockingCodes={{ area_in_use: AREA_TEXTS.inUseHint }}
      onCloseAutoFocus={onCloseAutoFocus}
      onConfirm={async () => {
        if (!area) return;
        await remove.mutateAsync(area.id);
        notify.success(AREA_TEXTS.removed);
        onRemoved();
      }}
    />
  );
}

export function RemoveSectorDialog({
  sector,
  open,
  onOpenChange,
  onRemoved,
  onCloseAutoFocus,
}: {
  sector: Pick<Sector, "id" | "name"> | null;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onRemoved: () => void;
  onCloseAutoFocus?: (event: Event) => void;
}) {
  const remove = useRemoveSector();
  return (
    <ConfirmDialog
      open={open}
      onOpenChange={onOpenChange}
      title={`Remover o setor ${sector?.name ?? ""}?`}
      description="Ele sai da vistoria e não recebe mais observações, tarefas nem rotinas. O que já foi registrado continua com o nome dele. Esta ação não pode ser desfeita."
      confirmLabel="Remover"
      pendingLabel="Removendo…"
      onCloseAutoFocus={onCloseAutoFocus}
      onConfirm={async () => {
        if (!sector) return;
        await remove.mutateAsync(sector.id);
        notify.success(AREA_TEXTS.sectorRemoved);
        onRemoved();
      }}
    />
  );
}
