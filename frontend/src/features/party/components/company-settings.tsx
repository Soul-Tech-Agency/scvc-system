"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { CircleAlert, Info } from "lucide-react";
import { useRouter } from "next/navigation";
import { useEffect, useRef, useState } from "react";
import { useForm } from "react-hook-form";

import { CompanyKindBadge, RoleBadge } from "@/components/shared/company-badges";
import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { ErrorAlert } from "@/components/shared/error-state";
import { Form } from "@/components/shared/form";
import { FormField } from "@/components/shared/form-field";
import { LabeledValue, LabeledValueList } from "@/components/shared/labeled-value";
import { PageHeader } from "@/components/shared/page-header";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Separator } from "@/components/ui/separator";
import { Skeleton } from "@/components/ui/skeleton";
import { useActiveCompany, type ActiveCompany } from "@/lib/account/active-company-context";
import { useLeaveActiveCompany } from "@/lib/account/company-choice";
import { companyQueryOptions, type Company } from "@/lib/account/queries";
import { errorMessage, isApiError } from "@/lib/api/api-error";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { documentTypeLabel, formatDocument } from "@/lib/formatters";
import { notify } from "@/lib/notify";
import { hasPermission } from "@/lib/permissions";
import { PICKER_PATH } from "@/lib/routes";

import { useLeaveCompany, useRemoveCompany, useUpdateCompany } from "../api/companies";
import {
  companyRenameSchema,
  type CompanyRenameInput,
  type CompanyRenameValues,
} from "../schemas/company-schema";
import { SaveButton } from "./save-button";

const TITLE = "Dados da companhia";
const RENAME_ERRORS: ApiErrorOptions<CompanyRenameInput> = {
  codes: { conflict: "none", network: "alert" },
};

function SettingsSkeleton() {
  return (
    <div role="status" aria-busy="true" className="flex flex-col gap-8">
      <span className="sr-only">Carregando…</span>
      {[0, 1, 2].map((section) => (
        <div key={section} className="flex flex-col gap-3">
          <Skeleton className="h-6 w-40" />
          <Skeleton className="h-10" />
          <Skeleton className="h-10" />
        </div>
      ))}
    </div>
  );
}

function IdentityRows({ company }: { company: Company }) {
  return (
    <>
      <LabeledValue
        label={documentTypeLabel(company.document)}
        value={<span className="tabular-nums">{formatDocument(company.document)}</span>}
      />
      <LabeledValue label="Tipo" value={<CompanyKindBadge kind={company.kind} />} />
    </>
  );
}

function CompanyDataSection({ company, canRename }: { company: Company; canRename: boolean }) {
  const queryClient = useQueryClient();
  const update = useUpdateCompany(company.id);
  const [conflict, setConflict] = useState<string | null>(null);
  const form = useForm<CompanyRenameInput, unknown, CompanyRenameValues>({
    resolver: zodResolver(companyRenameSchema),
    mode: "onTouched",
    defaultValues: { name: company.name },
  });

  if (!canRename) {
    return (
      <div className="flex flex-col gap-4">
        <Alert variant="info" role="status">
          <Info aria-hidden="true" />
          <AlertDescription>Você pode ver estes dados, mas não pode alterá-los.</AlertDescription>
        </Alert>
        <LabeledValueList>
          <LabeledValue label="Nome da companhia" value={company.name} />
          <IdentityRows company={company} />
        </LabeledValueList>
        <p className="text-sm text-muted-foreground">O documento e o tipo não podem ser alterados.</p>
      </div>
    );
  }

  const onSubmit = async (values: CompanyRenameValues) => {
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
    const fresh = await queryClient.fetchQuery({ ...companyQueryOptions(company.id), staleTime: 0 });
    form.reset({ name: fresh.name });
    setConflict(null);
  };

  return (
    <Form form={form} onSubmit={onSubmit} apiErrors={RENAME_ERRORS} className="gap-4">
      {conflict ? (
        <Alert variant="destructive" role="alert">
          <CircleAlert aria-hidden="true" />
          <AlertDescription className="flex flex-col items-start gap-3">
            <p>{conflict}</p>
            <Button type="button" variant="outline" className="text-foreground" onClick={() => void refresh()}>
              Atualizar
            </Button>
          </AlertDescription>
        </Alert>
      ) : null}
      <FormField
        control={form.control}
        name="name"
        label="Nome da companhia"
        render={({ field, controlProps }) => (
          <Input {...controlProps} {...field} autoComplete="organization" />
        )}
      />
      <LabeledValueList>
        <IdentityRows company={company} />
      </LabeledValueList>
      <p className="text-sm text-muted-foreground">O documento e o tipo não podem ser alterados.</p>
      <SaveButton />
    </Form>
  );
}

export function useExitAfterLeaving(): (companyId: string) => void {
  const router = useRouter();
  const leaveActiveCompany = useLeaveActiveCompany();
  const leaving = useRef<string | null>(null);

  useEffect(
    () => () => {
      if (leaving.current) leaveActiveCompany(leaving.current);
    },
    [leaveActiveCompany],
  );

  return (companyId: string) => {
    leaving.current = companyId;
    router.replace(PICKER_PATH);
  };
}

function Settings({ active, company }: { active: ActiveCompany; company: Company }) {
  const { membership } = active;
  const isOwner = membership.role === "owner";
  const canRename = hasPermission(membership, "company:update");
  const memberId = membership.member_id;
  const leave = useLeaveCompany(company.id);
  const remove = useRemoveCompany(company.id);
  const exit = useExitAfterLeaving();
  const [confirmingLeave, setConfirmingLeave] = useState(false);
  const [confirmingRemove, setConfirmingRemove] = useState(false);

  return (
    <div className="flex flex-col gap-8">
      <section aria-labelledby="dados" className="flex flex-col gap-4">
        <h2 id="dados" className="text-lg font-semibold">
          Dados
        </h2>
        <CompanyDataSection company={company} canRename={canRename} />
      </section>
      <Separator />
      <section aria-labelledby="participacao" className="flex flex-col gap-4">
        <h2 id="participacao" className="text-lg font-semibold">
          Sua participação
        </h2>
        <LabeledValueList>
          <LabeledValue label="Seu perfil" value={<RoleBadge role={membership.role} />} />
        </LabeledValueList>
        <p className="text-sm text-muted-foreground">
          Se você deixar a companhia, perde o acesso a ela.
        </p>
        {memberId ? (
          <div className="flex justify-end">
            <Button
              type="button"
              variant="outline"
              className="max-sm:h-11 max-sm:w-full"
              onClick={() => setConfirmingLeave(true)}
            >
              Deixar a companhia
            </Button>
          </div>
        ) : null}
      </section>
      {isOwner ? (
        <>
          <Separator />
          <section aria-labelledby="remover" className="flex flex-col gap-4">
            <h2 id="remover" className="text-lg font-semibold">
              Remover a companhia
            </h2>
            <div className="flex flex-col gap-4 rounded-lg border border-destructive/40 p-4">
              <p className="text-sm">
                Ninguém mais consegue abrir a companhia e as chaves de integração dela deixam de
                funcionar. Os dados continuam guardados.
              </p>
              <div className="flex justify-end">
                <Button
                  type="button"
                  variant="destructive"
                  className="max-sm:h-11 max-sm:w-full"
                  onClick={() => setConfirmingRemove(true)}
                >
                  Remover companhia
                </Button>
              </div>
            </div>
          </section>
        </>
      ) : null}
      <ConfirmDialog
        open={confirmingLeave}
        onOpenChange={setConfirmingLeave}
        title={`Deixar a companhia ${company.name}?`}
        description="Você perde o acesso a ela. Para voltar, um dono precisa adicionar você de novo."
        confirmLabel="Deixar a companhia"
        pendingLabel="Saindo…"
        blockingCodes={{ last_owner: "Torne outra pessoa dona antes, ou apague a companhia." }}
        onConfirm={async () => {
          if (!memberId) return;
          await leave.mutateAsync(memberId);
          notify.success(`Você deixou ${company.name}.`);
          exit(company.id);
        }}
      />
      <ConfirmDialog
        open={confirmingRemove}
        onOpenChange={setConfirmingRemove}
        title={`Remover a companhia ${company.name}?`}
        description={
          <>
            <span className="block">
              A companhia some da lista de todos os membros, ninguém mais consegue abri-la e as
              chaves de integração dela deixam de funcionar. Os dados continuam guardados: para
              apagá-los de vez, peça em Companhias removidas.
            </span>
            <span className="mt-2 block">O botão é liberado quando o nome estiver igual.</span>
          </>
        }
        confirmText={company.name}
        confirmTextLabel="Para confirmar, digite o nome da companhia"
        confirmLabel="Remover companhia"
        pendingLabel="Removendo…"
        onConfirm={async () => {
          await remove.mutateAsync();
          notify.success("Companhia removida.");
          exit(company.id);
        }}
      />
    </div>
  );
}

export function CompanySettings() {
  const active = useActiveCompany();
  const companyId = active?.company.id ?? "";
  const query = useQuery({ ...companyQueryOptions(companyId), enabled: active !== null });

  let content;
  if (!active || query.isPending) {
    content = <SettingsSkeleton />;
  } else if (!query.data) {
    content = (
      <ErrorAlert message={errorMessage(query.error)} onRetry={() => void query.refetch()} />
    );
  } else {
    content = <Settings active={active} company={query.data} />;
  }

  return (
    <div className="mx-auto w-full max-w-2xl">
      <PageHeader title={TITLE} description={active?.company.name} />
      {content}
    </div>
  );
}
