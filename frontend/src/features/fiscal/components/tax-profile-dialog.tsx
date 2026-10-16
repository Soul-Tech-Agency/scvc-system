"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { Info } from "lucide-react";
import { useState } from "react";
import { useForm } from "react-hook-form";

import { Form } from "@/components/shared/form";
import { FormField } from "@/components/shared/form-field";
import { SubmitButton } from "@/components/shared/submit-button";
import { Alert, AlertDescription } from "@/components/ui/alert";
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
import { NAME_MAX_LENGTH } from "@/lib/form-schemas";
import { notify } from "@/lib/notify";
import { useReturnFocus } from "@/lib/use-return-focus";

import { useRegisterTaxProfile, useRenameTaxProfile, type TaxProfile } from "../api/tax-profiles";
import { taxProfileSchema, type TaxProfileInput, type TaxProfileValues } from "../schemas/tax-profile-schema";

export const TAX_PROFILE_DIALOG_TEXTS = {
  newTitle: "Novo perfil fiscal",
  description: "Um tipo de cliente com tributação própria, como uma cooperativa.",
  systemNote: "Este perfil é escolhido pelo sistema pelos dados do parceiro. Você pode mudar o nome, mas não removê-lo.",
  name: "Nome",
  cancel: "Cancelar",
  register: "Cadastrar perfil",
  registering: "Cadastrando…",
  save: "Salvar",
  saving: "Salvando…",
  registered: "Perfil cadastrado.",
  saved: "Alterações salvas.",
} as const;

const API_ERRORS: ApiErrorOptions<TaxProfileInput> = {
  codes: { tax_profile_name_in_use: "name" },
};

export function TaxProfileDialog({
  open,
  onOpenChange,
  profile,
}: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  profile: TaxProfile | null;
}) {
  const register = useRegisterTaxProfile();
  const rename = useRenameTaxProfile(profile?.id ?? "");
  const returnFocus = useReturnFocus();
  const [wasOpen, setWasOpen] = useState(open);
  const form = useForm<TaxProfileInput, unknown, TaxProfileValues>({
    resolver: zodResolver(taxProfileSchema),
    mode: "onTouched",
    defaultValues: { name: profile?.name ?? "" },
  });

  if (open !== wasOpen) {
    setWasOpen(open);
    if (open) form.reset({ name: profile?.name ?? "" });
  }

  const pending = register.isPending || rename.isPending;

  const onSubmit = async ({ name }: TaxProfileValues) => {
    if (profile) {
      await rename.mutateAsync(name);
      notify.success(TAX_PROFILE_DIALOG_TEXTS.saved);
    } else {
      await register.mutateAsync(name);
      notify.success(TAX_PROFILE_DIALOG_TEXTS.registered);
    }
    onOpenChange(false);
  };

  return (
    <Dialog
      open={open}
      onOpenChange={(next) => {
        if (!pending) onOpenChange(next);
      }}
    >
      <DialogContent
        className="sm:max-w-md"
        showCloseButton={!pending}
        onOpenAutoFocus={(event) => {
          returnFocus.onOpenAutoFocus();
          event.preventDefault();
          form.setFocus("name");
        }}
        onCloseAutoFocus={returnFocus.onCloseAutoFocus}
      >
        <DialogHeader>
          <DialogTitle>{profile ? `Renomear o perfil ${profile.name}` : TAX_PROFILE_DIALOG_TEXTS.newTitle}</DialogTitle>
          <DialogDescription>{TAX_PROFILE_DIALOG_TEXTS.description}</DialogDescription>
        </DialogHeader>
        <Form form={form} onSubmit={onSubmit} apiErrors={API_ERRORS} warnOnLeave={false} className="gap-4">
          {profile?.system_key ? (
            <Alert variant="info" role="note">
              <Info aria-hidden="true" />
              <AlertDescription>{TAX_PROFILE_DIALOG_TEXTS.systemNote}</AlertDescription>
            </Alert>
          ) : null}
          <FormField
            control={form.control}
            name="name"
            label={TAX_PROFILE_DIALOG_TEXTS.name}
            render={({ field, controlProps }) => (
              <Input {...controlProps} {...field} autoComplete="off" maxLength={NAME_MAX_LENGTH} className="max-md:h-11" />
            )}
          />
          <DialogFooter>
            <Button
              type="button"
              variant="outline"
              disabled={pending}
              onClick={() => onOpenChange(false)}
              className="max-sm:h-11"
            >
              {TAX_PROFILE_DIALOG_TEXTS.cancel}
            </Button>
            <SubmitButton
              pendingLabel={profile ? TAX_PROFILE_DIALOG_TEXTS.saving : TAX_PROFILE_DIALOG_TEXTS.registering}
              className="max-sm:h-11"
            >
              {profile ? TAX_PROFILE_DIALOG_TEXTS.save : TAX_PROFILE_DIALOG_TEXTS.register}
            </SubmitButton>
          </DialogFooter>
        </Form>
      </DialogContent>
    </Dialog>
  );
}
