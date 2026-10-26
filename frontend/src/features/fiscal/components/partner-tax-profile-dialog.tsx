"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useQueryClient } from "@tanstack/react-query";
import { TriangleAlert } from "lucide-react";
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
import { Skeleton } from "@/components/ui/skeleton";
import { useCan } from "@/lib/account/active-company-context";
import { isApiError } from "@/lib/api/api-error";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { notify } from "@/lib/notify";
import { useReturnFocus } from "@/lib/use-return-focus";

import { partnerTaxProfileKeys, useUpdatePartnerTaxProfile, type PartnerTaxProfile } from "../api/partner-tax-profiles";
import { taxProfileKeys } from "../api/tax-profiles";
import { REMOVED_PARTNER_LABEL } from "../lib/labels";
import {
  AUTOMATIC_PROFILE,
  partnerTaxProfileSchema,
  type PartnerTaxProfileInput,
  type PartnerTaxProfileValues,
} from "../schemas/partner-tax-profile-schema";
import { AlertButton, ErrorNotice, REFRESH_LABEL } from "./page-parts";
import { TaxProfileSelect } from "./tax-profile-select";
import { TextLink } from "@/components/shared/text-link";

export const PARTNER_DIALOG_TEXTS = {
  description: "O perfil decide quais regras fiscais as notas dele usam.",
  profile: "Perfil",
  help: "Automático: o sistema escolhe pelo CPF ou CNPJ e pela inscrição estadual do parceiro.",
  noAutomatic:
    "A inscrição estadual deste parceiro não é um número nem ISENTO, então o sistema não consegue escolher o perfil dele. Corrija o cadastro do parceiro ou escolha um perfil.",
  openPartner: "Abrir parceiro",
  cancel: "Cancelar",
  save: "Salvar",
  saving: "Salvando…",
  saved: "Alterações salvas.",
} as const;

const API_ERRORS: ApiErrorOptions<PartnerTaxProfileInput> = {
  codes: { not_found: "none", conflict: "none" },
};

export function automaticLabel(profile: Pick<PartnerTaxProfile, "derived_profile_name" | "derived_profile_id">): string {
  return profile.derived_profile_id
    ? `Automático (${profile.derived_profile_name ?? ""})`
    : "Automático (sem perfil)";
}

export function partnerName(profile: Pick<PartnerTaxProfile, "partner_name">): string {
  return profile.partner_name ?? REMOVED_PARTNER_LABEL;
}

export function savedAnnouncement(profile: PartnerTaxProfile): string {
  return profile.source === "set" && profile.profile_name
    ? `Perfil de ${partnerName(profile)}: ${profile.profile_name}.`
    : `Perfil de ${partnerName(profile)}: automático.`;
}

type DialogAlert = { message: string; refresh: boolean };

export function PartnerTaxProfileDialog({
  open,
  onOpenChange,
  profile,
  loading,
  onSaved,
  onCloseAutoFocus,
}: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  profile: PartnerTaxProfile | null;
  loading: boolean;
  onSaved: (profile: PartnerTaxProfile) => void;
  onCloseAutoFocus?: (event: Event) => void;
}) {
  const queryClient = useQueryClient();
  const canReadProfiles = useCan("tax_profile:read");
  const canUpdatePartner = useCan("partner:update");
  const update = useUpdatePartnerTaxProfile();
  const returnFocus = useReturnFocus(onCloseAutoFocus);
  const [alert, setAlert] = useState<DialogAlert | null>(null);
  const [shown, setShown] = useState<string | null>(null);
  const form = useForm<PartnerTaxProfileInput, unknown, PartnerTaxProfileValues>({
    resolver: zodResolver(partnerTaxProfileSchema),
    defaultValues: { profile: null },
  });

  const key = open && profile ? `${profile.partner_id}:${profile.source}:${profile.profile_id ?? ""}` : null;
  if (key !== shown) {
    setShown(key);
    setAlert(null);
    if (profile) {
      form.reset({ profile: profile.source === "set" && profile.profile_id ? profile.profile_id : AUTOMATIC_PROFILE });
    }
  }

  const onSubmit = async ({ profile: profileId }: PartnerTaxProfileValues) => {
    if (!profile) return;
    setAlert(null);
    try {
      const saved = await update.mutateAsync({ partnerId: profile.partner_id, profileId });
      notify.success(PARTNER_DIALOG_TEXTS.saved);
      onSaved(saved);
      onOpenChange(false);
    } catch (error) {
      if (isApiError(error) && error.status === 404) {
        setAlert({ message: error.message, refresh: false });
        void queryClient.invalidateQueries({ queryKey: partnerTaxProfileKeys.lists() });
      } else if (isApiError(error) && error.status === 409) {
        setAlert({ message: error.message, refresh: true });
      }
      throw error;
    }
  };

  const pending = update.isPending;
  const title = profile ? `Perfil fiscal de ${partnerName(profile)}` : PARTNER_DIALOG_TEXTS.profile;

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
          form.setFocus("profile");
        }}
        onCloseAutoFocus={returnFocus.onCloseAutoFocus}
      >
        <DialogHeader>
          <DialogTitle>{title}</DialogTitle>
          <DialogDescription>{PARTNER_DIALOG_TEXTS.description}</DialogDescription>
        </DialogHeader>
        <Form form={form} onSubmit={onSubmit} apiErrors={API_ERRORS} warnOnLeave={false} className="gap-4">
          {alert ? (
            <ErrorNotice message={alert.message}>
              {alert.refresh ? (
                <AlertButton
                  onClick={() => {
                    setAlert(null);
                    void queryClient.invalidateQueries({ queryKey: taxProfileKeys.all });
                  }}
                >
                  {REFRESH_LABEL}
                </AlertButton>
              ) : null}
            </ErrorNotice>
          ) : null}
          {loading || !profile ? (
            <div className="flex flex-col gap-2">
              <span className="sr-only">Carregando…</span>
              <Skeleton className="h-4 w-20" />
              <Skeleton className="h-9 w-full" />
            </div>
          ) : (
            <>
              <FormField
                control={form.control}
                name="profile"
                label={PARTNER_DIALOG_TEXTS.profile}
                description={canReadProfiles ? PARTNER_DIALOG_TEXTS.help : undefined}
                render={({ field, controlProps }) => (
                  <TaxProfileSelect
                    {...controlProps}
                    ref={field.ref}
                    value={field.value}
                    onChange={field.onChange}
                    onBlur={field.onBlur}
                    disabled={pending}
                    leading={{ value: AUTOMATIC_PROFILE, label: automaticLabel(profile) }}
                  />
                )}
              />
              {profile.derived_profile_id === null ? (
                <Alert variant="warning" role="status">
                  <TriangleAlert aria-hidden="true" />
                  <AlertDescription className="flex flex-col items-start gap-2">
                    <p>{PARTNER_DIALOG_TEXTS.noAutomatic}</p>
                    {canUpdatePartner && profile.partner_name !== null ? (
                      <TextLink href={`/parceiros/${profile.partner_id}`}>{PARTNER_DIALOG_TEXTS.openPartner}</TextLink>
                    ) : null}
                  </AlertDescription>
                </Alert>
              ) : null}
            </>
          )}
          <DialogFooter>
            <Button
              type="button"
              variant="outline"
              disabled={pending}
              onClick={() => onOpenChange(false)}
              className="max-sm:h-11"
            >
              {PARTNER_DIALOG_TEXTS.cancel}
            </Button>
            <SubmitButton
              pendingLabel={PARTNER_DIALOG_TEXTS.saving}
              disabled={!canReadProfiles || loading || !profile}
              className="max-sm:h-11"
            >
              {PARTNER_DIALOG_TEXTS.save}
            </SubmitButton>
          </DialogFooter>
        </Form>
      </DialogContent>
    </Dialog>
  );
}
