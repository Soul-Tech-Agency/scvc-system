"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { Eye, EyeOff, Info } from "lucide-react";
import { useState } from "react";
import { useForm } from "react-hook-form";

import { FileInput } from "@/components/shared/file-input";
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
import { InputGroup, InputGroupAddon, InputGroupButton, InputGroupInput } from "@/components/ui/input-group";
import { NETWORK_ERROR_MESSAGE, isApiError, isHandledByTheShell } from "@/lib/api/api-error";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { notify } from "@/lib/notify";
import { useReturnFocus } from "@/lib/use-return-focus";

import { useSetCertificate } from "../api/fiscal-profile";
import {
  CERTIFICATE_ACCEPT,
  CERTIFICATE_FILE_MESSAGES,
  CERTIFICATE_MAX_BYTES,
  certificateSchema,
  type CertificateInput,
  type CertificateValues,
} from "../schemas/certificate-schema";
import { ErrorNotice, RETRY_LABEL } from "./page-parts";

export const CERTIFICATE_TEXTS = {
  sendTitle: "Enviar certificado digital",
  replaceTitle: "Trocar certificado digital",
  description: "O certificado A1 (arquivo .pfx) e a senha dele. Sem um certificado válido, a companhia não emite notas.",
  replaceDescription: "O certificado atual deixa de valer e é trocado por este.",
  file: "Arquivo do certificado",
  password: "Senha do certificado",
  showPassword: "Mostrar senha",
  hidePassword: "Ocultar senha",
  cnpjNote: "O certificado precisa ser da mesma empresa: os 8 primeiros números do CNPJ têm de ser iguais.",
  cpfNote: "O certificado precisa ser do mesmo CPF da companhia.",
  sealedNote: "O arquivo e a senha ficam guardados com criptografia.",
  send: "Enviar certificado",
  replace: "Trocar certificado",
  pending: "Enviando…",
  cancel: "Cancelar",
  success: "Certificado enviado.",
} as const;

const HANDLED_HERE = ["not_found", "conflict", "forbidden", "bad_request", "gateway_error", "network"];

const API_ERRORS: ApiErrorOptions<CertificateInput> = {
  codes: Object.fromEntries(HANDLED_HERE.map((code) => [code, "none" as const])),
};

const EMPTY: CertificateInput = { file: null, password: "" };

type DialogAlert = { message: string; retry: boolean };

export type CertificateDialogProps = {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  replacing: boolean;
  documentKind: "cnpj" | "cpf";
  onSent: () => void;
  onCloseAutoFocus?: (event: Event) => void;
};

export function CertificateDialog({
  open,
  onOpenChange,
  replacing,
  documentKind,
  onSent,
  onCloseAutoFocus,
}: CertificateDialogProps) {
  const send = useSetCertificate();
  const returnFocus = useReturnFocus(onCloseAutoFocus);
  const [visible, setVisible] = useState(false);
  const [alert, setAlert] = useState<DialogAlert | null>(null);
  const [wasOpen, setWasOpen] = useState(open);
  const form = useForm<CertificateInput, unknown, CertificateValues>({
    resolver: zodResolver(certificateSchema),
    mode: "onTouched",
    defaultValues: EMPTY,
  });

  if (open !== wasOpen) {
    setWasOpen(open);
    if (!open) {
      setAlert(null);
      setVisible(false);
      form.reset(EMPTY);
    }
  }

  const close = (next: boolean) => {
    if (send.isPending) return;
    onOpenChange(next);
  };

  const onSubmit = async (values: CertificateValues) => {
    setAlert(null);
    try {
      await send.mutateAsync({ file: values.file, password: values.password });
    } catch (error) {
      if (isHandledByTheShell(error)) throw error;
      if (isApiError(error)) {
        const keepsPassword = error.status === 0;
        if (!keepsPassword) form.setValue("password", "");
        if (error.status === 0) setAlert({ message: NETWORK_ERROR_MESSAGE, retry: false });
        else if (error.status === 404) setAlert({ message: error.message, retry: false });
        else if (error.status === 409) setAlert({ message: error.message, retry: true });
        else if (error.status === 403) {
          notify.error(error.message);
          onOpenChange(false);
        } else if (error.status === 400 || error.status === 502) notify.error(error.message);
        if (error.status === 422 && error.field !== "file") form.setFocus("password");
      }
      throw error;
    }
    notify.success(CERTIFICATE_TEXTS.success);
    onSent();
    onOpenChange(false);
  };

  const note = documentKind === "cpf" ? CERTIFICATE_TEXTS.cpfNote : CERTIFICATE_TEXTS.cnpjNote;

  return (
    <Dialog open={open} onOpenChange={close}>
      <DialogContent
        className="sm:max-w-lg"
        showCloseButton={!send.isPending}
        onOpenAutoFocus={(event) => {
          returnFocus.onOpenAutoFocus();
          event.preventDefault();
          form.setFocus("file");
        }}
        onCloseAutoFocus={returnFocus.onCloseAutoFocus}
        onEscapeKeyDown={(event) => {
          if (send.isPending) event.preventDefault();
        }}
        onInteractOutside={(event) => {
          if (send.isPending) event.preventDefault();
        }}
      >
        <DialogHeader>
          <DialogTitle>{replacing ? CERTIFICATE_TEXTS.replaceTitle : CERTIFICATE_TEXTS.sendTitle}</DialogTitle>
          <DialogDescription>
            {replacing
              ? `${CERTIFICATE_TEXTS.description} ${CERTIFICATE_TEXTS.replaceDescription}`
              : CERTIFICATE_TEXTS.description}
          </DialogDescription>
        </DialogHeader>
        <Form form={form} onSubmit={onSubmit} apiErrors={API_ERRORS} warnOnLeave={false} className="gap-4">
          {alert ? (
            <ErrorNotice message={alert.message}>
              {alert.retry ? (
                <Button type="submit" variant="outline" size="sm" className="text-foreground max-md:h-11">
                  {RETRY_LABEL}
                </Button>
              ) : null}
            </ErrorNotice>
          ) : null}
          <FormField
            control={form.control}
            name="file"
            label={CERTIFICATE_TEXTS.file}
            render={({ field, controlProps }) => (
              <FileInput
                {...controlProps}
                ref={field.ref}
                name={field.name}
                value={field.value}
                onChange={field.onChange}
                onBlur={field.onBlur}
                accept={CERTIFICATE_ACCEPT}
                maxBytes={CERTIFICATE_MAX_BYTES}
                messages={CERTIFICATE_FILE_MESSAGES}
              />
            )}
          />
          <FormField
            control={form.control}
            name="password"
            label={CERTIFICATE_TEXTS.password}
            render={({ field, controlProps }) => (
              <InputGroup className="max-md:h-11">
                <InputGroupInput
                  {...controlProps}
                  {...field}
                  type={visible ? "text" : "password"}
                  autoComplete="off"
                  spellCheck={false}
                />
                <InputGroupAddon align="inline-end">
                  <InputGroupButton
                    type="button"
                    size="icon-xs"
                    aria-label={visible ? CERTIFICATE_TEXTS.hidePassword : CERTIFICATE_TEXTS.showPassword}
                    aria-pressed={visible}
                    onClick={() => setVisible((current) => !current)}
                    className="max-md:size-9"
                  >
                    {visible ? <EyeOff aria-hidden="true" /> : <Eye aria-hidden="true" />}
                  </InputGroupButton>
                </InputGroupAddon>
              </InputGroup>
            )}
          />
          <Alert variant="info" role="note">
            <Info aria-hidden="true" />
            <AlertDescription>{`${note} ${CERTIFICATE_TEXTS.sealedNote}`}</AlertDescription>
          </Alert>
          <DialogFooter>
            <Button
              type="button"
              variant="outline"
              disabled={send.isPending}
              onClick={() => onOpenChange(false)}
              className="max-sm:h-11"
            >
              {CERTIFICATE_TEXTS.cancel}
            </Button>
            <SubmitButton pendingLabel={CERTIFICATE_TEXTS.pending} className="max-sm:h-11">
              {replacing ? CERTIFICATE_TEXTS.replace : CERTIFICATE_TEXTS.send}
            </SubmitButton>
          </DialogFooter>
        </Form>
      </DialogContent>
    </Dialog>
  );
}
