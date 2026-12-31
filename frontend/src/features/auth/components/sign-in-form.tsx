"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useQuery } from "@tanstack/react-query";
import { CircleCheck, Info } from "lucide-react";
import Link from "next/link";
import { useRouter } from "next/navigation";
import { useEffect } from "react";
import { useForm, useWatch } from "react-hook-form";

import { AuthCard } from "@/components/shared/auth-card";
import { ContactInput } from "@/components/shared/contact-input";
import { Form } from "@/components/shared/form";
import { FormField } from "@/components/shared/form-field";
import { SubmitButton } from "@/components/shared/submit-button";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { meQueryOptions } from "@/lib/account/queries";
import { contactKind, type ContactKind } from "@/lib/masks";
import { usePublicFlow } from "@/lib/public-flow";
import { safeReturnPath, withReturnPath, type SignInReason } from "@/lib/return-path";
import { CONFIRM_PATH, PICKER_PATH, SIGN_UP_PATH } from "@/lib/routes";
import { useSearchParam } from "@/lib/use-search-param";

import { useRequestCode } from "../api/codes";
import { signInSchema, type SignInInput, type SignInValues } from "../schemas/sign-in-schema";

const CONTACT_HELPERS: Record<ContactKind, string | undefined> = {
  empty: "Enviamos um código de acesso, sem senha. Se você não tem e-mail, digite só o celular.",
  email: "O código será enviado por e-mail.",
  phone: "O código será enviado por WhatsApp.",
  unknown: undefined,
};

function ReasonAlert({ reason }: { reason: SignInReason | null }) {
  if (reason === "sessao") {
    return (
      <Alert variant="info" role="status">
        <Info aria-hidden="true" />
        <AlertDescription>Sua sessão terminou. Entre de novo para continuar.</AlertDescription>
      </Alert>
    );
  }
  if (reason === "conta-removida") {
    return (
      <Alert variant="success" role="status">
        <CircleCheck aria-hidden="true" />
        <AlertDescription>Sua conta foi removida.</AlertDescription>
      </Alert>
    );
  }
  return null;
}

function readReason(value: string | null): SignInReason | null {
  return value === "sessao" || value === "conta-removida" ? value : null;
}

export function SignInForm({
  returnPath,
  reason,
}: {
  returnPath: string | null;
  reason: SignInReason | null;
}) {
  const router = useRouter();
  const { setFlow } = usePublicFlow();
  const me = useQuery(meQueryOptions());
  const requestCode = useRequestCode();
  const form = useForm<SignInInput, unknown, SignInValues>({
    resolver: zodResolver(signInSchema),
    mode: "onTouched",
    defaultValues: { contact: "" },
  });
  const contact = useWatch({ control: form.control, name: "contact" });
  const signedIn = Boolean(me.data);

  useEffect(() => {
    if (signedIn) router.replace(returnPath ?? PICKER_PATH);
  }, [signedIn, returnPath, router]);

  const onSubmit = async (values: SignInValues) => {
    await requestCode.mutateAsync(values.contact);
    setFlow({
      contact: values.contact,
      purpose: "login",
      codeRequestedAt: Date.now(),
    });
    router.push(withReturnPath(CONFIRM_PATH, returnPath));
  };

  return (
    <AuthCard
      title="Entrar"
      description="Informe seu e-mail ou celular. Enviamos um código de acesso, sem senha."
      footer={
        <p>
          Ainda não tem conta?{" "}
          <Link
            href={withReturnPath(SIGN_UP_PATH, returnPath)}
            onClick={() => setFlow(null)}
            className="font-medium text-primary underline underline-offset-4"
          >
            Criar conta
          </Link>
        </p>
      }
    >
      <Form
        form={form}
        onSubmit={onSubmit}
        warnOnLeave={false}
        apiErrors={{ fallback: "alert" }}
        className="gap-6"
      >
        <ReasonAlert reason={reason} />
        <FormField
          control={form.control}
          name="contact"
          label="E-mail ou celular"
          description={CONTACT_HELPERS[contactKind(contact)]}
          render={({ field, controlProps }) => (
            <ContactInput {...controlProps} {...field} autoFocus />
          )}
        />
        <SubmitButton size="lg" className="w-full" pendingLabel="Enviando código…">
          Receber código
        </SubmitButton>
      </Form>
    </AuthCard>
  );
}

export function SignInFromUrl() {
  const returnPath = safeReturnPath(useSearchParam("retorno"));
  const reason = readReason(useSearchParam("motivo"));
  return <SignInForm returnPath={returnPath} reason={reason} />;
}
