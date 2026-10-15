"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useQueryClient } from "@tanstack/react-query";
import { CircleAlert } from "lucide-react";
import { useState } from "react";
import { useForm } from "react-hook-form";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { ErrorAlert } from "@/components/shared/error-state";
import { Form } from "@/components/shared/form";
import { FormField } from "@/components/shared/form-field";
import { LabeledValue, LabeledValueList } from "@/components/shared/labeled-value";
import { PageHeader } from "@/components/shared/page-header";
import { SectionNav } from "@/components/shared/section-nav";
import { Alert, AlertDescription } from "@/components/ui/alert";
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

import { useRemoveMe, useUpdateMe } from "../api/users";
import { profileSchema, type ProfileInput, type ProfileValues } from "../schemas/profile-schema";
import { SaveButton } from "./save-button";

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

function ProfileData({ me }: { me: Me }) {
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
      <LabeledValueList>
        <LabeledValue label="E-mail" value={me.email} />
        <LabeledValue
          label="Celular"
          value={<span className="tabular-nums">{formatPhone(me.phone)}</span>}
        />
        <LabeledValue
          label={documentTypeLabel(me.document)}
          value={<span className="tabular-nums">{formatDocument(me.document)}</span>}
        />
      </LabeledValueList>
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
          <ProfileData me={me.data} />
        </section>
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
          description="Você perde o acesso a todas as companhias e não consegue mais entrar com este e-mail ou celular."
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
