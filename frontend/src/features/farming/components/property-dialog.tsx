"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useEffect, type FormEvent } from "react";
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
import type { ApiErrorOptions } from "@/lib/form-errors";
import { notify } from "@/lib/notify";
import { useReturnFocus } from "@/lib/use-return-focus";

import { useRegisterProperty, useRenameProperty, type Property } from "../api/fields";
import { propertySchema, type PropertyInput, type PropertyValues } from "../schemas/field-schemas";

export const PROPERTY_DIALOG_TEXTS = {
  description: "Use o nome que a fazenda tem para vocês. Exemplo: Paraúna.",
  createTitle: "Nova propriedade",
  create: "Cadastrar propriedade",
  created: "Propriedade cadastrada.",
  saved: "Alterações salvas.",
};

const API_ERRORS: ApiErrorOptions<PropertyInput> = { codes: { property_name_in_use: "name" } };

function stopOuterSubmit(event: FormEvent) {
  event.stopPropagation();
}

function PropertyForm({
  property,
  onSaved,
  onCancel,
}: {
  property: Property | null;
  onSaved: (property: Property) => void;
  onCancel: () => void;
}) {
  const register = useRegisterProperty();
  const rename = useRenameProperty();
  const form = useForm<PropertyInput, unknown, PropertyValues>({
    resolver: zodResolver(propertySchema),
    mode: "onTouched",
    defaultValues: { name: property?.name ?? "" },
  });

  useEffect(() => {
    form.setFocus("name");
  }, [form]);

  const onSubmit = async ({ name }: PropertyValues) => {
    if (property) {
      const saved = name === property.name ? property : await rename.mutateAsync({ id: property.id, name });
      notify.success(PROPERTY_DIALOG_TEXTS.saved);
      onSaved(saved);
      return;
    }
    const created = await register.mutateAsync(name);
    notify.success(PROPERTY_DIALOG_TEXTS.created);
    onSaved(created);
  };

  return (
    <Form form={form} onSubmit={onSubmit} apiErrors={API_ERRORS} warnOnLeave={false} className="gap-4">
      <FormField
        control={form.control}
        name="name"
        label="Nome"
        render={({ field, controlProps }) => <Input {...controlProps} {...field} autoComplete="off" maxLength={200} />}
      />
      <DialogFooter>
        <Button type="button" variant="outline" onClick={onCancel}>
          {CANCEL_LABEL}
        </Button>
        <SubmitButton pendingLabel={property ? "Salvando…" : "Cadastrando…"}>
          {property ? "Salvar" : PROPERTY_DIALOG_TEXTS.create}
        </SubmitButton>
      </DialogFooter>
    </Form>
  );
}

export function PropertyDialog({
  open,
  onOpenChange,
  property = null,
  onSaved,
  onCloseAutoFocus,
}: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  property?: Property | null;
  onSaved?: (property: Property) => void;
  onCloseAutoFocus?: (event: Event) => void;
}) {
  const returnFocus = useReturnFocus(onCloseAutoFocus);
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent
        className="sm:max-w-md"
        onOpenAutoFocus={returnFocus.onOpenAutoFocus}
        onCloseAutoFocus={returnFocus.onCloseAutoFocus}
        onSubmit={stopOuterSubmit}
      >
        <DialogHeader>
          <DialogTitle>
            {property ? `Renomear a propriedade ${property.name}` : PROPERTY_DIALOG_TEXTS.createTitle}
          </DialogTitle>
          <DialogDescription>{PROPERTY_DIALOG_TEXTS.description}</DialogDescription>
        </DialogHeader>
        {open ? (
          <PropertyForm
            property={property}
            onCancel={() => onOpenChange(false)}
            onSaved={(saved) => {
              onSaved?.(saved);
              onOpenChange(false);
            }}
          />
        ) : null}
      </DialogContent>
    </Dialog>
  );
}
