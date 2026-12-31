"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useEffect, useRef, useState, type FormEvent } from "react";
import { useForm, useWatch } from "react-hook-form";

import { FormField } from "@/components/shared/form-field";
import { PendingButton } from "@/components/shared/pending-button";
import { PhoneInput } from "@/components/shared/phone-input";
import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { useActiveCompany, useCan } from "@/lib/account/active-company-context";
import { isHandledByTheShell } from "@/lib/api/api-error";
import { useReturnFocus } from "@/lib/use-return-focus";

import { usePartnerOf, type Employee } from "../api/employees";
import { useInviteToTimeClock } from "../api/time-clock-access";
import { invitationHref, isSamePhone, signUpAddress } from "../lib/invitation";
import { nameOf, phoneText } from "../lib/labels";
import { accessSchema, type AccessInput, type AccessValues } from "../schemas/staff-schemas";
import { ProblemAlert, problemOf, type Problem } from "./dialog-parts";

const OPEN_WHATSAPP = "Abrir o WhatsApp";

function InviteForm({
  invite,
  employee,
  invitedPhone,
  onClose,
  onRefresh,
}: {
  invite: ReturnType<typeof useInviteToTimeClock>;
  employee: Employee;
  invitedPhone: string | null;
  onClose: () => void;
  onRefresh: () => void;
}) {
  const company = useActiveCompany()?.company.name ?? "";
  const partner = usePartnerOf(employee.partner_id, { enabled: useCan("partner:read") });
  const [problem, setProblem] = useState<Problem | null>(null);
  const [blockedHref, setBlockedHref] = useState<string | null>(null);
  const link = useRef<HTMLAnchorElement>(null);
  useEffect(() => {
    if (blockedHref) link.current?.focus();
  }, [blockedHref]);
  const submitButton = useRef<HTMLButtonElement>(null);
  const saving = invite.isPending;
  useEffect(() => {
    if (problem && !saving) submitButton.current?.focus();
  }, [problem, saving]);
  const name = nameOf(employee);
  const registered = partner.data?.phone ?? null;
  const form = useForm<AccessInput, unknown, AccessValues>({
    resolver: zodResolver(accessSchema),
    mode: "onTouched",
    values: { contact: registered ?? invitedPhone ?? "" },
    resetOptions: { keepDirtyValues: true },
  });
  const typed = accessSchema.safeParse({ contact: useWatch({ control: form.control, name: "contact" }) });
  const contact = typed.success ? typed.data.contact : null;
  const differs = registered !== null && contact !== null && !isSamePhone(contact, registered);
  const sentElsewhere =
    registered !== null &&
    invitedPhone !== null &&
    !isSamePhone(invitedPhone, registered) &&
    !isSamePhone(invitedPhone, contact);

  const submit = (event: FormEvent) => {
    if (blockedHref) return event.preventDefault();
    const valid = accessSchema.safeParse(form.getValues()).success;
    const tab = valid && !saving ? window.open("about:blank", "_blank") : null;
    if (tab) tab.opener = null;
    void form.handleSubmit(async ({ contact }) => {
      setProblem(null);
      let phone: string;
      try {
        phone = (await invite.mutateAsync(contact)).phone ?? contact;
      } catch (error) {
        tab?.close();
        if (!isHandledByTheShell(error)) setProblem(problemOf(error));
        return;
      }
      const href = invitationHref(phone, name, company, signUpAddress());
      if (!tab) return setBlockedHref(href);
      tab.location.replace(href);
      onClose();
    })(event);
  };

  return (
    <form noValidate onSubmit={submit} className="flex flex-col gap-6">
      <DialogHeader>
        <DialogTitle className="pr-6">{`Convidar ${name} para bater o ponto`}</DialogTitle>
        <DialogDescription>Abrimos o seu WhatsApp com a mensagem pronta. É você quem envia.</DialogDescription>
      </DialogHeader>
      {problem ? (
        <ProblemAlert
          problem={problem}
          onRefresh={() => {
            onClose();
            onRefresh();
          }}
        />
      ) : null}
      <fieldset disabled={saving} className="flex flex-col gap-4">
        <FormField
          control={form.control}
          name="contact"
          label="Celular do funcionário"
          description={
            sentElsewhere
              ? `${isSamePhone(contact, registered) ? "O campo mostra o celular do cadastro. " : ""}O último convite foi para o celular ${phoneText(invitedPhone)}.`
              : undefined
          }
          render={({ field, controlProps }) => (
            <PhoneInput
              {...controlProps}
              value={field.value}
              onChange={field.onChange}
              onBlur={field.onBlur}
              ref={field.ref}
              name={field.name}
              autoComplete="off"
              autoFocus
              readOnly={blockedHref !== null}
              className="max-md:h-11"
            />
          )}
        />
        {differs ? (
          <ProblemAlert
            problem={{
              variant: "warning",
              message: `Este celular é diferente do que está no cadastro de ${name}. Confira antes de enviar. O cadastro não muda.`,
            }}
          />
        ) : null}
      </fieldset>
      {blockedHref ? (
        <ProblemAlert
          problem={{ variant: "warning", message: "O navegador bloqueou o WhatsApp. Toque no botão para abrir." }}
        />
      ) : null}
      <DialogFooter>
        <Button type="button" variant="outline" disabled={saving} onClick={onClose}>
          {blockedHref ? "Fechar" : "Cancelar"}
        </Button>
        {blockedHref ? (
          <Button asChild>
            <a ref={link} href={blockedHref} target="_blank" rel="noopener noreferrer" onClick={onClose}>
              {OPEN_WHATSAPP}
            </a>
          </Button>
        ) : (
          <PendingButton ref={submitButton} type="submit" pending={saving} pendingLabel={OPEN_WHATSAPP}>
            {OPEN_WHATSAPP}
          </PendingButton>
        )}
      </DialogFooter>
    </form>
  );
}

export function TimeClockInviteDialog({
  open,
  onOpenChange,
  ...form
}: {
  employee: Employee;
  invitedPhone: string | null;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onRefresh: () => void;
}) {
  const returnFocus = useReturnFocus();
  const invite = useInviteToTimeClock(form.employee.id);
  const changeOpen = (next: boolean) => {
    if (!invite.isPending) onOpenChange(next);
  };
  return (
    <Dialog open={open} onOpenChange={changeOpen}>
      <DialogContent
        className="max-h-[90dvh] overflow-y-auto sm:max-w-lg"
        onOpenAutoFocus={returnFocus.onOpenAutoFocus}
        onCloseAutoFocus={returnFocus.onCloseAutoFocus}
      >
        <InviteForm {...form} invite={invite} onClose={() => onOpenChange(false)} />
      </DialogContent>
    </Dialog>
  );
}
