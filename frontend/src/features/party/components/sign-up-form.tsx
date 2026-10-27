"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import Link from "next/link";
import { useRouter } from "next/navigation";
import { useId, useState } from "react";
import { Controller, useForm, useWatch } from "react-hook-form";

import { AuthCard } from "@/components/shared/auth-card";
import { DocumentInput } from "@/components/shared/document-input";
import { Form } from "@/components/shared/form";
import { FormField } from "@/components/shared/form-field";
import { PhoneInput } from "@/components/shared/phone-input";
import { SubmitButton } from "@/components/shared/submit-button";
import { FieldErrorMessage } from "@/components/shared/form-field";
import { FieldLegend, FieldSet } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { RadioGroup } from "@/components/ui/radio-group";
import { isApiError } from "@/lib/api/api-error";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { formatContact } from "@/lib/formatters";
import { emailSchema, phoneSchema } from "@/lib/form-schemas";
import { usePublicFlow } from "@/lib/public-flow";
import { SIGN_IN_PATH, safeReturnPath, withReturnPath } from "@/lib/return-path";
import { CONFIRM_PATH } from "@/lib/routes";
import { useSearchParam } from "@/lib/use-search-param";

import { useRegisterUser } from "../api/users";
import { signUpSchema, type SignUpInput, type SignUpValues } from "../schemas/sign-up-schema";
import { RadioChoice } from "./radio-choice";

const DUPLICATE_CODES = ["email_in_use", "phone_in_use"];

const API_ERRORS: ApiErrorOptions<SignUpInput> = {
  codes: {
    email_in_use: "email",
    phone_in_use: "phone",
    document_in_use: "document",
    too_many_requests: "alert",
    network: "alert",
  },
};

const CHANNEL_SHOWN = "Campos do canal do código mostrados";
const CHANNEL_HIDDEN = "Campos do canal do código ocultos";

const validEmail = emailSchema();
const validPhone = phoneSchema();

function sendTo(schema: typeof validEmail | typeof validPhone, value: string): string | null {
  const result = schema.safeParse(value);
  return result.success ? `Enviar para ${formatContact(result.data)}` : null;
}

export function SignUpForm({ returnPath }: { returnPath: string | null }) {
  const router = useRouter();
  const { setFlow } = usePublicFlow();
  const register = useRegisterUser();
  const form = useForm<SignUpInput, unknown, SignUpValues>({
    resolver: zodResolver(signUpSchema),
    mode: "onTouched",
    defaultValues: {
      name: "",
      document: "",
      email: "",
      phone: "",
      confirmation_channel: "whatsapp",
    },
  });
  const [email, phone] = useWatch({ control: form.control, name: ["email", "phone"] });
  const [announcement, setAnnouncement] = useState("");
  const channelErrorId = useId();
  const hasEmail = email.trim() !== "";
  const signInHref = withReturnPath(SIGN_IN_PATH, returnPath);

  const duplicateHint = (type: string) =>
    DUPLICATE_CODES.includes(type) ? (
      <>
        Se a conta é sua e ainda não foi confirmada, use{" "}
        <Link href={signInHref} className="font-medium text-primary underline underline-offset-4">
          Entrar
        </Link>{" "}
        com o contato pelo qual escolheu receber o código.
      </>
    ) : null;

  const onSubmit = async (values: SignUpValues) => {
    const { email: typedEmail, ...rest } = values;
    const byWhatsApp = typedEmail === null || values.confirmation_channel === "whatsapp";
    try {
      await register.mutateAsync(
        typedEmail === null ? { ...rest, confirmation_channel: "whatsapp" } : { ...rest, email: typedEmail },
      );
    } catch (error) {
      if (isApiError(error) && error.code === "invalid" && error.field === "confirmation_channel") {
        form.setValue("confirmation_channel", "whatsapp");
      }
      throw error;
    }
    setFlow({
      contact: byWhatsApp || typedEmail === null ? values.phone : typedEmail,
      purpose: "sign_up",
      codeRequestedAt: Date.now(),
    });
    router.push(withReturnPath(CONFIRM_PATH, returnPath));
  };

  return (
    <AuthCard
      title="Criar conta"
      description="Preencha seus dados. Enviamos um código para confirmar."
      footer={
        <p>
          Já tem conta?{" "}
          <Link href={signInHref} className="font-medium text-primary underline underline-offset-4">
            Entrar
          </Link>
        </p>
      }
    >
      <Form form={form} onSubmit={onSubmit} apiErrors={API_ERRORS} className="gap-6">
        <FormField
          control={form.control}
          name="name"
          label="Nome completo"
          render={({ field, controlProps }) => (
            <Input {...controlProps} {...field} autoComplete="name" autoFocus className="h-11" />
          )}
        />
        <FormField
          control={form.control}
          name="document"
          label="CPF ou CNPJ"
          description="Pessoa física usa CPF; pessoa jurídica usa CNPJ."
          render={({ field, controlProps }) => (
            <DocumentInput {...controlProps} {...field} className="h-11" />
          )}
        />
        <FormField
          control={form.control}
          name="phone"
          label="Celular"
          description="É por ele que você entra e recebe o código. Confira os números."
          errorHint={duplicateHint}
          render={({ field, controlProps }) => (
            <PhoneInput {...controlProps} {...field} className="h-11" />
          )}
        />
        <FormField
          control={form.control}
          name="email"
          label="E-mail"
          optional
          description={hasEmail ? undefined : "Sem e-mail? Deixe em branco. Enviaremos o código pelo WhatsApp."}
          errorHint={duplicateHint}
          render={({ field, controlProps }) => (
            <Input
              {...controlProps}
              {...field}
              onChange={(event) => {
                const next = event.target.value.trim() !== "";
                if (next !== hasEmail) {
                  setAnnouncement(next ? CHANNEL_SHOWN : CHANNEL_HIDDEN);
                  if (!next) form.setValue("confirmation_channel", "whatsapp");
                }
                field.onChange(event);
              }}
              type="email"
              inputMode="email"
              autoComplete="email"
              placeholder="nome@empresa.com.br"
              className="h-11"
            />
          )}
        />
        <p aria-live="polite" className="sr-only">
          {announcement}
        </p>
        <Controller
          control={form.control}
          name="confirmation_channel"
          render={({ field, fieldState }) => hasEmail ? (
            <FieldSet className="gap-0" data-invalid={fieldState.invalid || undefined}>
              <FieldLegend variant="label">Receber o código por</FieldLegend>
              <RadioGroup
                ref={field.ref}
                name={field.name}
                value={field.value}
                onValueChange={field.onChange}
                aria-describedby={fieldState.error ? channelErrorId : undefined}
                className="grid gap-2 sm:grid-cols-2"
              >
                <RadioChoice
                  value="whatsapp"
                  label="WhatsApp"
                  description={sendTo(validPhone, phone)}
                  invalid={fieldState.invalid}
                />
                <RadioChoice
                  value="email"
                  label="E-mail"
                  description={sendTo(validEmail, email)}
                  invalid={fieldState.invalid}
                />
              </RadioGroup>
              {fieldState.error?.message ? (
                <div className="mt-2">
                  <FieldErrorMessage id={channelErrorId} message={fieldState.error.message} />
                </div>
              ) : null}
            </FieldSet>
          ) : <></>}
        />
        <SubmitButton size="lg" className="w-full" pendingLabel="Criando conta…">
          Criar conta
        </SubmitButton>
      </Form>
    </AuthCard>
  );
}

export function SignUpFromUrl() {
  return <SignUpForm returnPath={safeReturnPath(useSearchParam("retorno"))} />;
}
