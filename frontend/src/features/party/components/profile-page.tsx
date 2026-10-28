"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useQueryClient } from "@tanstack/react-query";
import { CircleAlert, Clock } from "lucide-react";
import { useEffect, useId, useRef, useState, type ReactNode, type Ref } from "react";
import { useForm } from "react-hook-form";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { ErrorAlert } from "@/components/shared/error-state";
import { Form } from "@/components/shared/form";
import { FormField } from "@/components/shared/form-field";
import { LabeledValue, LabeledValueList } from "@/components/shared/labeled-value";
import { PageHeader } from "@/components/shared/page-header";
import { SectionNav } from "@/components/shared/section-nav";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Separator } from "@/components/ui/separator";
import { Skeleton } from "@/components/ui/skeleton";
import { useActiveCompany } from "@/lib/account/active-company-context";
import { useEndSession } from "@/lib/account/end-session";
import { meQueryOptions, useMe, type Me } from "@/lib/account/queries";
import { errorMessage, isApiError } from "@/lib/api/api-error";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { documentTypeLabel, formatDocument, formatPhone } from "@/lib/formatters";
import { notify } from "@/lib/notify";
import { signInHref } from "@/lib/return-path";
import { ACCOUNT_SECTION_LABEL, ACCOUNT_SECTION_LINKS } from "@/lib/routes";

import { contactOf, type ContactChannel } from "../api/contact-changes";
import { useRemoveMe, useUpdateMe } from "../api/users";
import { profileSchema, type ProfileInput, type ProfileValues } from "../schemas/profile-schema";
import { ContactChangeDialog, type ContactChangeMode } from "./contact-change-dialog";
import {
  ContactChangeStatus,
  useContactChangeProgress,
  type ApplyingChange,
} from "./contact-change-status";
import { NO_EMAIL } from "./no-email";
import { SaveButton } from "./save-button";

export const UNPROVEN_EMAIL_BADGE = "Não confirmado";
export const UNPROVEN_EMAIL_HELP = 'Confirme o e-mail para também poder entrar com ele. Não é seu? Use "Alterar e-mail".';
export const UNPROVEN_PHONE_HELP = 'Confirme o celular para também poder entrar com ele. Não é seu? Use "Alterar celular".';

const UNPROVEN_HELP: Readonly<Record<ContactChannel, string>> = {
  email: UNPROVEN_EMAIL_HELP,
  phone: UNPROVEN_PHONE_HELP,
};

const CONFIRM_LABEL: Readonly<Record<ContactChannel, string>> = {
  email: "Confirmar e-mail",
  phone: "Confirmar celular",
};

const CONTACT_CHANGE_HELP =
  "Ao trocar o e-mail ou o celular, enviamos um código para o novo contato. Você sai dos outros aparelhos.";

const NAME_ERRORS: ApiErrorOptions<ProfileInput> = {
  codes: { network: "alert", conflict: "none" },
};

function ProfileSkeleton() {
  return (
    <div role="status" aria-busy="true" className="flex flex-col gap-4">
      <span className="sr-only">Carregando…</span>
      <Skeleton className="h-6 w-32" />
      <Skeleton className="h-10" />
      <Skeleton className="h-6" />
      <Skeleton className="h-6" />
      <Skeleton className="h-6" />
    </div>
  );
}

type ContactRowsProps = {
  me: Me;
  applying: Readonly<Record<ContactChannel, ApplyingChange | null>>;
  onChangeContact: (channel: ContactChannel, mode?: ContactChangeMode) => void;
  onRetry: (channel: ContactChannel) => void;
};

const CHANGE_LABEL: Readonly<Record<ContactChannel, string>> = {
  email: "Alterar e-mail",
  phone: "Alterar celular",
};

function ChangeContactButton({
  channel,
  waiting,
  adding,
  onChangeContact,
  buttonRef,
}: {
  channel: ContactChannel;
  waiting: boolean;
  adding: boolean;
  onChangeContact: (channel: ContactChannel) => void;
  buttonRef?: Ref<HTMLButtonElement>;
}) {
  return (
    <Button
      ref={buttonRef}
      type="button"
      variant="outline"
      aria-label={adding ? undefined : CHANGE_LABEL[channel]}
      aria-disabled={waiting || undefined}
      onClick={() => {
        if (!waiting) onChangeContact(channel);
      }}
      className="aria-disabled:cursor-not-allowed aria-disabled:opacity-50 max-sm:h-11"
    >
      {adding ? "Adicionar e-mail" : "Alterar"}
    </Button>
  );
}

function UnprovenContact({
  channel,
  value,
  waiting,
  onChangeContact,
}: {
  channel: ContactChannel;
  value: ReactNode;
  waiting: boolean;
  onChangeContact: (channel: ContactChannel, mode?: ContactChangeMode) => void;
}) {
  const helpId = useId();
  const buttonClasses = "aria-disabled:cursor-not-allowed aria-disabled:opacity-50 max-sm:h-11";
  return (
    <>
      <span className="flex flex-wrap items-center gap-2">
        <span className="min-w-0 break-words">{value}</span>
        <Badge variant="warning">
          <Clock aria-hidden="true" />
          {UNPROVEN_EMAIL_BADGE}
        </Badge>
      </span>
      <span id={helpId} className="mt-1 block text-sm text-muted-foreground">
        {UNPROVEN_HELP[channel]}
      </span>
      <span className="mt-2 flex flex-wrap gap-2">
        <Button
          type="button"
          size="sm"
          aria-describedby={helpId}
          aria-disabled={waiting || undefined}
          onClick={() => {
            if (!waiting) onChangeContact(channel, "confirm");
          }}
          className={buttonClasses}
        >
          {CONFIRM_LABEL[channel]}
        </Button>
        <Button
          type="button"
          variant="outline"
          size="sm"
          aria-describedby={helpId}
          aria-disabled={waiting || undefined}
          onClick={() => {
            if (!waiting) onChangeContact(channel, "change");
          }}
          className={buttonClasses}
        >
          {CHANGE_LABEL[channel]}
        </Button>
      </span>
    </>
  );
}

function ContactRows({ me, applying, onChangeContact, onRetry }: ContactRowsProps) {
  const unproven = me.email !== null && !me.email_proven;
  const phoneUnproven = !me.phone_proven;
  const emailButton = useRef<HTMLButtonElement>(null);
  const phoneButton = useRef<HTMLButtonElement>(null);
  const wasUnproven = useRef(unproven);
  const wasPhoneUnproven = useRef(phoneUnproven);

  useEffect(() => {
    if (wasUnproven.current && !unproven) emailButton.current?.focus();
    wasUnproven.current = unproven;
  }, [unproven]);

  useEffect(() => {
    if (wasPhoneUnproven.current && !phoneUnproven) phoneButton.current?.focus();
    wasPhoneUnproven.current = phoneUnproven;
  }, [phoneUnproven]);

  const row = (channel: ContactChannel, label: string, value: ReactNode, withAction = true) => {
    const change = applying[channel];
    return (
      <>
        <LabeledValueList>
          <LabeledValue
            label={label}
            value={value}
            action={
              withAction ? (
                <ChangeContactButton
                  channel={channel}
                  waiting={change !== null && !change.stalled}
                  adding={contactOf(me, channel) === null}
                  onChangeContact={onChangeContact}
                  buttonRef={channel === "email" ? emailButton : phoneButton}
                />
              ) : null
            }
          />
        </LabeledValueList>
        <ContactChangeStatus
          channel={channel}
          change={change}
          current={contactOf(me, channel)}
          onRetry={() => onRetry(channel)}
          onRestart={() => onChangeContact(channel, change?.mode === "confirm" ? "confirm" : undefined)}
        />
      </>
    );
  };

  const emailChange = applying.email;
  return (
    <div className="flex flex-col gap-3">
      {me.email !== null && unproven
        ? row(
            "email",
            "E-mail",
            <UnprovenContact
              channel="email"
              value={me.email}
              waiting={emailChange !== null && !emailChange.stalled}
              onChangeContact={onChangeContact}
            />,
            false,
          )
        : row(
            "email",
            "E-mail",
            me.email ?? (
              <>
                <span className="block text-muted-foreground">{NO_EMAIL}</span>
                <span className="block text-sm text-muted-foreground">Com um e-mail você também recebe códigos e avisos por ele.</span>
              </>
            ),
          )}
      {phoneUnproven
        ? row(
            "phone",
            "Celular",
            <UnprovenContact
              channel="phone"
              value={<span className="tabular-nums">{formatPhone(me.phone)}</span>}
              waiting={applying.phone !== null && !applying.phone.stalled}
              onChangeContact={onChangeContact}
            />,
            false,
          )
        : row("phone", "Celular", <span className="tabular-nums">{formatPhone(me.phone)}</span>)}
      <LabeledValueList>
        <LabeledValue
          label={documentTypeLabel(me.document)}
          value={<span className="tabular-nums">{formatDocument(me.document)}</span>}
        />
      </LabeledValueList>
      <p className="text-sm text-muted-foreground">{CONTACT_CHANGE_HELP}</p>
    </div>
  );
}

function ProfileData({ me, ...contacts }: ContactRowsProps) {
  const queryClient = useQueryClient();
  const update = useUpdateMe();
  const [conflict, setConflict] = useState<string | null>(null);
  const form = useForm<ProfileInput, unknown, ProfileValues>({
    resolver: zodResolver(profileSchema),
    mode: "onTouched",
    defaultValues: { name: me.name },
  });

  const onSubmit = async (values: ProfileValues) => {
    setConflict(null);
    try {
      await update.mutateAsync({ name: values.name });
    } catch (error) {
      if (isApiError(error) && error.code === "conflict") setConflict(error.message);
      throw error;
    }
    notify.success("Alterações salvas.");
  };

  const refresh = async () => {
    const fresh = await queryClient.fetchQuery({ ...meQueryOptions(), staleTime: 0 });
    form.reset({ name: fresh.name });
    setConflict(null);
  };

  return (
    <Form form={form} onSubmit={onSubmit} apiErrors={NAME_ERRORS} className="gap-4">
      {conflict ? (
        <Alert variant="destructive" role="alert">
          <CircleAlert aria-hidden="true" />
          <AlertDescription className="flex flex-col items-start gap-3">
            <p>{conflict}</p>
            <Button
              type="button"
              variant="outline"
              className="text-foreground"
              onClick={() => void refresh()}
            >
              Atualizar
            </Button>
          </AlertDescription>
        </Alert>
      ) : null}
      <FormField
        control={form.control}
        name="name"
        label="Nome"
        render={({ field, controlProps }) => (
          <Input {...controlProps} {...field} autoComplete="name" />
        )}
      />
      <ContactRows me={me} {...contacts} />
      <SaveButton />
    </Form>
  );
}

export function ProfilePage() {
  const me = useMe();
  const active = useActiveCompany();
  const remove = useRemoveMe();
  const endSession = useEndSession();
  const [confirming, setConfirming] = useState(false);
  const progress = useContactChangeProgress();
  const [changing, setChanging] = useState(false);
  const [channel, setChannel] = useState<ContactChannel>("email");
  const [mode, setMode] = useState<ContactChangeMode>("change");

  const changeContact = (next: ContactChannel, nextMode?: ContactChangeMode) => {
    setChannel(next);
    setMode(nextMode ?? (me.data && contactOf(me.data, next) === null ? "add" : "change"));
    setChanging(true);
  };

  let content;
  if (me.isPending) {
    content = <ProfileSkeleton />;
  } else if (!me.data) {
    content = <ErrorAlert message={errorMessage(me.error)} onRetry={() => void me.refetch()} />;
  } else {
    content = (
      <div className="flex flex-col gap-8">
        <section aria-labelledby="seus-dados" className="flex flex-col gap-4">
          <h2 id="seus-dados" className="text-lg font-semibold">
            Seus dados
          </h2>
          <ProfileData
            me={me.data}
            applying={progress.applying}
            onChangeContact={changeContact}
            onRetry={progress.retry}
          />
          <p aria-live="polite" className="sr-only">
            {progress.announcement}
          </p>
        </section>
        <ContactChangeDialog
          channel={channel}
          current={contactOf(me.data, channel)}
          mode={mode}
          open={changing}
          onOpenChange={setChanging}
          onConfirmed={(destination) => progress.start(channel, destination, mode)}
        />
        <Separator />
        <section aria-labelledby="remover-conta" className="flex flex-col gap-4">
          <h2 id="remover-conta" className="text-lg font-semibold">
            Remover minha conta
          </h2>
          <p className="text-sm">
            Você perde o acesso a todas as companhias e não consegue mais entrar. Se você é o
            único dono de uma companhia, passe a posse para outra pessoa ou remova a companhia
            antes.
          </p>
          <div className="flex justify-end">
            <Button
              type="button"
              variant="destructive"
              className="max-sm:h-11 max-sm:w-full"
              onClick={() => setConfirming(true)}
            >
              Remover minha conta
            </Button>
          </div>
        </section>
        <ConfirmDialog
          open={confirming}
          onOpenChange={setConfirming}
          title="Remover sua conta?"
          description={`Você perde o acesso a todas as companhias e não consegue mais entrar com ${me.data.email === null || !me.data.email_proven ? "este celular" : !me.data.phone_proven ? "este e-mail" : "este e-mail ou celular"}.`}
          confirmText="REMOVER"
          confirmLabel="Remover minha conta"
          pendingLabel="Removendo…"
          blockingCodes={{
            last_owner: active
              ? "Passe a posse para outra pessoa em Membros, ou remova a companhia em Dados da companhia."
              : null,
          }}
          onConfirm={async () => {
            await remove.mutateAsync();
            endSession(signInHref(null, "conta-removida"));
          }}
        />
      </div>
    );
  }

  return (
    <div className="mx-auto w-full max-w-2xl">
      <PageHeader title="Meu perfil" />
      <SectionNav label={ACCOUNT_SECTION_LABEL} links={ACCOUNT_SECTION_LINKS} />
      {content}
    </div>
  );
}
