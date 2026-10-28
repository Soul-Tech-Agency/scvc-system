"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { Info } from "lucide-react";
import { useEffect, useId, useState } from "react";
import { useForm, useFormState } from "react-hook-form";

import {
  CODE_MESSAGES,
  CODE_STEP_ALERTS,
  CodeField,
  ResendCode,
  resendAvailableAt,
} from "@/components/shared/code-confirmation";
import { Form } from "@/components/shared/form";
import { FormField, type FormFieldRenderProps } from "@/components/shared/form-field";
import { Phone } from "@/components/shared/formatted-values";
import { LabeledValue, LabeledValueList } from "@/components/shared/labeled-value";
import { PendingButton } from "@/components/shared/pending-button";
import { PhoneInput } from "@/components/shared/phone-input";
import { TwoStepDialog, type DialogStep } from "@/components/shared/two-step-dialog";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { isApiError } from "@/lib/api/api-error";
import { applyApiError, type ApiErrorOptions } from "@/lib/form-errors";
import { formatContact } from "@/lib/formatters";
import { notify } from "@/lib/notify";

import {
  useConfirmContactChange,
  useRequestContactChange,
  type ContactChannel,
} from "../api/contact-changes";
import {
  contactConfirmSchema,
  contactRequestSchema,
  newContactSchema,
  type ContactConfirmInput,
  type ContactConfirmValues,
  type ContactRequestInput,
  type ContactRequestValues,
} from "../schemas/contact-change-schema";

type ChannelTexts = {
  title: string;
  description: string;
  currentLabel: string;
  fieldLabel: string;
  helper: string;
  sameContactHelper: string;
  confirmTitle: string;
  sentTo: (destination: string) => string;
  sentToNewContact: string;
  correct: string;
  confirm: string;
};

export const CONTACT_CHANGE_TEXTS: Readonly<Record<ContactChannel, ChannelTexts>> = {
  email: {
    title: "Alterar e-mail",
    description:
      "Enviaremos um código de 6 dígitos para o novo e-mail. O e-mail só muda depois que você digitar o código.",
    currentLabel: "E-mail atual",
    fieldLabel: "Novo e-mail",
    helper: "O código será enviado por e-mail.",
    sameContactHelper: "Digite o mesmo e-mail para o qual pedimos o código.",
    confirmTitle: "Confirme o novo e-mail",
    sentTo: (destination) =>
      `Enviamos um código de 6 dígitos para ${destination}. O código vale por 10 minutos.`,
    sentToNewContact:
      "Enviamos um código de 6 dígitos para o novo e-mail. O código vale por 10 minutos.",
    correct: "Corrigir o e-mail",
    confirm: "Confirmar e-mail",
  },
  phone: {
    title: "Alterar celular",
    description:
      "Enviaremos um código de 6 dígitos por WhatsApp para o novo celular. O celular só muda depois que você digitar o código.",
    currentLabel: "Celular atual",
    fieldLabel: "Novo celular",
    helper: "O código será enviado por WhatsApp.",
    sameContactHelper: "Digite o mesmo celular para o qual pedimos o código.",
    confirmTitle: "Confirme o novo celular",
    sentTo: (destination) =>
      `Enviamos um código de 6 dígitos por WhatsApp para ${destination}. O código vale por 10 minutos.`,
    sentToNewContact:
      "Enviamos um código de 6 dígitos por WhatsApp para o novo celular. O código vale por 10 minutos.",
    correct: "Corrigir o celular",
    confirm: "Confirmar celular",
  },
};

export const ADD_EMAIL_TEXTS: ChannelTexts = {
  ...CONTACT_CHANGE_TEXTS.email,
  title: "Adicionar e-mail",
  description: "Enviaremos um código de 6 dígitos para o e-mail. Ele só vale depois que você digitar o código.",
  fieldLabel: "E-mail",
  confirmTitle: "Confirme o e-mail",
  sentToNewContact: "Enviamos um código de 6 dígitos para o e-mail. O código vale por 10 minutos.",
};

export const CONFIRM_EMAIL_TEXTS: ChannelTexts = {
  ...ADD_EMAIL_TEXTS,
  title: "Confirmar e-mail",
};

export const CONFIRM_PHONE_TEXTS: ChannelTexts = {
  ...CONTACT_CHANGE_TEXTS.phone,
  title: "Confirmar celular",
  confirmTitle: "Confirme o celular",
  sentToNewContact:
    "Enviamos um código de 6 dígitos por WhatsApp para o celular. O código vale por 10 minutos.",
};

export function confirmEmailDescription(email: string): string {
  return `Enviaremos um código de 6 dígitos para ${email}. Até você confirmar, entre pelo WhatsApp.`;
}

export function confirmPhoneDescription(phone: string): string {
  return `Enviaremos um código de 6 dígitos pelo WhatsApp para ${phone}. Até você confirmar, entre pelo e-mail.`;
}

export type ContactChangeMode = "change" | "add" | "confirm";

export const SESSIONS_NOTICE =
  "Ao confirmar, você sai dos outros aparelhos em que está conectado. Neste você continua.";
export const HAVE_CODE_LABEL = "Já tenho um código";
export const PREVIOUS_CODE_VOID = "O código enviado antes deixa de valer.";
const ANNOUNCE_DELAY_MS = 150;
const LINK_CLASSES = "h-auto min-h-11 self-start px-0 md:min-h-6";

const CONTACT_FIELDS = { email: "contact", phone: "contact" } as const;

const REQUEST_ERRORS: ApiErrorOptions<ContactRequestInput> = {
  fields: CONTACT_FIELDS,
  codes: {
    contact_unchanged: "contact",
    contact_in_use: "contact",
    ...CODE_STEP_ALERTS,
  },
};

const CONFIRM_CURRENT_ERRORS: ApiErrorOptions<ContactRequestInput> = {
  codes: {
    contact_unchanged: "alert",
    contact_in_use: "alert",
    ...CODE_STEP_ALERTS,
  },
  fallback: "alert",
};

const CONFIRM_ERRORS: ApiErrorOptions<ContactConfirmInput> = {
  codes: { invalid_code: "code", ...CODE_STEP_ALERTS },
};

const CONFIRM_WITH_CONTACT_ERRORS: ApiErrorOptions<ContactConfirmInput> = {
  ...CONFIRM_ERRORS,
  fields: CONTACT_FIELDS,
};

const RESEND_ERRORS: ApiErrorOptions<ContactConfirmInput> = { fallback: "alert" };

const RESEND_WITH_CONTACT_ERRORS: ApiErrorOptions<ContactConfirmInput> = {
  fields: CONTACT_FIELDS,
  codes: { contact_unchanged: "contact", contact_in_use: "contact" },
  fallback: "alert",
};

type Mode = "requested" | "has-code";

function contactInputRender(channel: ContactChannel) {
  return function renderContactInput({
    field,
    controlProps,
  }:
    | FormFieldRenderProps<ContactRequestInput, "contact">
    | FormFieldRenderProps<ContactConfirmInput, "contact">) {
    if (channel === "email") {
      return (
        <Input
          {...controlProps}
          {...field}
          type="email"
          inputMode="email"
          autoComplete="off"
          autoCapitalize="none"
          spellCheck={false}
        />
      );
    }
    return <PhoneInput {...controlProps} {...field} autoComplete="off" />;
  };
}

export type ContactChangeDialogProps = {
  channel: ContactChannel;
  current: string | null;
  mode?: ContactChangeMode;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onConfirmed: (destination: string) => void;
};

function ContactChangeFlow({
  channel,
  current,
  mode: changeMode = current === null ? "add" : "change",
  open,
  onOpenChange,
  onConfirmed,
}: ContactChangeDialogProps) {
  const confirmingCurrent = changeMode === "confirm" && current !== null;
  const texts = confirmingCurrent
    ? channel === "email"
      ? CONFIRM_EMAIL_TEXTS
      : CONFIRM_PHONE_TEXTS
    : current === null
      ? ADD_EMAIL_TEXTS
      : CONTACT_CHANGE_TEXTS[channel];
  const requestFormId = useId();
  const confirmFormId = useId();
  const request = useRequestContactChange();
  const confirm = useConfirmContactChange();
  const [step, setStep] = useState<DialogStep>(1);
  const [mode, setMode] = useState<Mode>("requested");
  const [destination, setDestination] = useState("");
  const [requestedAt, setRequestedAt] = useState<number | null>(null);
  const [resent, setResent] = useState(false);
  const [wrongAttempts, setWrongAttempts] = useState(0);
  const [corrected, setCorrected] = useState(false);
  const [requestedFor, setRequestedFor] = useState("");
  const withContact = mode === "has-code";
  const [requestButton, setRequestButton] = useState<HTMLButtonElement | null>(null);

  useEffect(() => {
    requestButton?.focus();
  }, [requestButton]);

  const requestForm = useForm<ContactRequestInput, unknown, ContactRequestValues>({
    resolver: zodResolver(contactRequestSchema(channel, confirmingCurrent ? null : current)),
    mode: "onTouched",
    defaultValues: { contact: confirmingCurrent ? current : "" },
  });
  const confirmForm = useForm<ContactConfirmInput, unknown, ContactConfirmValues>({
    resolver: zodResolver(contactConfirmSchema(channel, current, withContact)),
    mode: "onSubmit",
    reValidateMode: "onSubmit",
    defaultValues: { contact: "", code: "" },
  });
  const requesting = useFormState({ control: requestForm.control }).isSubmitting;
  const confirming = useFormState({ control: confirmForm.control }).isSubmitting;

  const onRequest = async (values: ContactRequestValues) => {
    const change = await request.mutateAsync({ channel, contact: values.contact });
    confirmForm.reset({ contact: "", code: "" });
    setDestination(change.destination);
    setMode("requested");
    setRequestedAt(Date.now());
    setResent(false);
    setWrongAttempts(0);
    setCorrected(false);
    setRequestedFor("");
    setStep(2);
    window.setTimeout(
      () => setRequestedFor(`Código pedido para ${formatContact(change.destination)}`),
      ANNOUNCE_DELAY_MS,
    );
  };

  const enterExistingCode = () => {
    confirmForm.reset({ contact: requestForm.getValues("contact"), code: "" });
    if (confirmingCurrent) setDestination(current);
    setMode(confirmingCurrent ? "requested" : "has-code");
    setRequestedAt(null);
    setResent(false);
    setWrongAttempts(0);
    setRequestedFor("");
    setStep(2);
  };

  const correct = () => {
    setCorrected(true);
    setStep(1);
  };

  const submitCode = () => {
    const element = document.getElementById(confirmFormId);
    if (element instanceof HTMLFormElement) element.requestSubmit();
  };

  const onConfirm = async (values: ContactConfirmValues) => {
    const contact = withContact ? values.contact : destination;
    let confirmed;
    try {
      confirmed = await confirm.mutateAsync({ channel, contact, code: values.code });
    } catch (error) {
      if (isApiError(error) && error.code === "invalid_code") {
        setWrongAttempts((count) => count + 1);
        confirmForm.setValue("code", "");
      }
      throw error;
    }
    onConfirmed(confirmed.destination);
    onOpenChange(false);
  };

  const resend = async () => {
    confirmForm.clearErrors("root.api");
    let contact = destination;
    if (withContact) {
      const valid = await confirmForm.trigger("contact");
      if (!valid) {
        confirmForm.setFocus("contact");
        return;
      }
      contact = newContactSchema(channel, current).parse(confirmForm.getValues("contact"));
    }
    try {
      await request.mutateAsync({ channel, contact });
    } catch (error) {
      applyApiError(confirmForm, error, withContact ? RESEND_WITH_CONTACT_ERRORS : RESEND_ERRORS);
      return;
    }
    setRequestedAt(Date.now());
    setResent(true);
    setWrongAttempts(0);
    confirmForm.clearErrors("code");
    confirmForm.setValue("code", "");
    notify.success(CODE_MESSAGES.resent);
  };

  const stepOne = (
    <Form
      id={requestFormId}
      form={requestForm}
      onSubmit={onRequest}
      apiErrors={confirmingCurrent ? CONFIRM_CURRENT_ERRORS : REQUEST_ERRORS}
      warnOnLeave={false}
      className="gap-4"
    >
      {current === null || confirmingCurrent ? null : (
        <LabeledValueList>
          <LabeledValue
            label={texts.currentLabel}
            value={channel === "email" ? current : <Phone value={current} />}
          />
        </LabeledValueList>
      )}
      {confirmingCurrent ? null : (
        <FormField
          control={requestForm.control}
          name="contact"
          label={texts.fieldLabel}
          description={texts.helper}
          note={corrected ? PREVIOUS_CODE_VOID : undefined}
          render={contactInputRender(channel)}
        />
      )}
      <Alert variant="info" role="note">
        <Info aria-hidden="true" />
        <AlertDescription>{SESSIONS_NOTICE}</AlertDescription>
      </Alert>
      <Button type="button" variant="link" className={LINK_CLASSES} onClick={enterExistingCode}>
        {HAVE_CODE_LABEL}
      </Button>
    </Form>
  );

  const stepTwo = (
    <Form
      id={confirmFormId}
      form={confirmForm}
      onSubmit={onConfirm}
      apiErrors={withContact ? CONFIRM_WITH_CONTACT_ERRORS : CONFIRM_ERRORS}
      warnOnLeave={false}
      className="gap-4"
    >
      {withContact ? (
        <FormField
          control={confirmForm.control}
          name="contact"
          label={texts.fieldLabel}
          description={texts.sameContactHelper}
          render={contactInputRender(channel)}
        />
      ) : null}
      <CodeField
        control={confirmForm.control}
        name="code"
        verb="confirmamos"
        onComplete={submitCode}
        wrongAttempts={wrongAttempts}
        resent={resent}
        autoFocus={false}
      />
      <div className="flex flex-col items-start gap-1">
        <ResendCode
          availableAt={requestedAt === null ? null : resendAvailableAt(requestedAt)}
          onResend={() => void resend()}
          pending={request.isPending}
        />
        {withContact || confirmingCurrent ? null : (
          <Button type="button" variant="link" className={LINK_CLASSES} onClick={correct}>
            {texts.correct}
          </Button>
        )}
      </div>
      <p aria-live="polite" className="sr-only">
        {requestedFor}
      </p>
    </Form>
  );

  return (
    <TwoStepDialog
      open={open}
      onOpenChange={onOpenChange}
      step={step}
      title={step === 1 ? texts.title : texts.confirmTitle}
      description={
        step === 1
          ? confirmingCurrent
            ? channel === "email"
              ? confirmEmailDescription(current)
              : confirmPhoneDescription(formatContact(current))
            : texts.description
          : withContact
            ? texts.sentToNewContact
            : texts.sentTo(formatContact(destination))
      }
      footer={
        <>
          <Button
            type="button"
            variant="outline"
            className="max-sm:h-11"
            onClick={() => onOpenChange(false)}
          >
            Cancelar
          </Button>
          {step === 1 ? (
            <PendingButton
              key="request"
              type="submit"
              form={requestFormId}
              pending={requesting}
              pendingLabel="Pedindo código…"
              ref={confirmingCurrent ? setRequestButton : undefined}
              className="max-sm:h-11"
            >
              Receber código
            </PendingButton>
          ) : (
            <PendingButton
              key="confirm"
              type="submit"
              form={confirmFormId}
              pending={confirming}
              pendingLabel="Confirmando…"
              className="max-sm:h-11"
            >
              {texts.confirm}
            </PendingButton>
          )}
        </>
      }
    >
      {step === 1 ? stepOne : stepTwo}
    </TwoStepDialog>
  );
}

export function ContactChangeDialog(props: ContactChangeDialogProps) {
  const [round, setRound] = useState(0);
  const [wasOpen, setWasOpen] = useState(props.open);

  if (props.open !== wasOpen) {
    setWasOpen(props.open);
    if (props.open) setRound((count) => count + 1);
  }

  return <ContactChangeFlow key={`${props.channel}-${props.mode ?? ""}-${round}`} {...props} />;
}
