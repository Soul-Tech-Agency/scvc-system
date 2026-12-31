"use client";

import { KeyRound, MoreHorizontal, Plus } from "lucide-react";
import Link from "next/link";
import { useQueryState } from "nuqs";
import { useState, type ReactNode } from "react";

import { AttentionButton, AttentionStrip, type AttentionLine } from "@/components/shared/attention-strip";
import { DataTable, createDataTableColumnHelper } from "@/components/shared/data-table";
import { EmptyState } from "@/components/shared/empty-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { DateTime } from "@/components/shared/formatted-values";
import { LoadingState } from "@/components/shared/loading-state";
import { PageHeader } from "@/components/shared/page-header";
import { Button } from "@/components/ui/button";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import { useCan, useIsOwner } from "@/lib/account/active-company-context";
import { isApiError } from "@/lib/api/api-error";
import { focusPageHeading } from "@/lib/focus-page-heading";
import { parseAsPage } from "@/lib/list-params";

import { useMemberNames } from "../api/assistant";
import {
  INTEGRATION_KEYS_PAGE_SIZE,
  useIntegrationKeys,
  type IntegrationKey,
} from "../api/integration-keys";
import {
  INTEGRATION_KEYS_TITLE,
  NEW_INTEGRATION_KEY_PATH,
  PAY_KEYS_TEXTS,
  integrationKeyPath,
  payKeyText,
  payKeysTitle,
  payPermissions,
  permissionCountText,
} from "./integration-key-labels";
import { KeyEnding } from "./integration-key-parts";
import { RevokeKeyDialog } from "./revoke-key-dialog";

const PAGE_SIZES = [INTEGRATION_KEYS_PAGE_SIZE] as const;
const DESCRIPTION =
  "Chaves permitem que um programa, como a automação da balança, acesse o sistema sem uma pessoa.";
const EMPTY_TITLE = "Nenhuma chave de integração";
const EMPTY_DESCRIPTION =
  "Crie uma chave para ligar um programa, como a automação da balança, a esta companhia.";

const NAME_LINK =
  "rounded-sm font-medium underline decoration-muted-foreground underline-offset-4 hover:decoration-foreground focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background focus-visible:outline-none";

function CreateLink({ children }: { children: ReactNode }) {
  return (
    <Button asChild>
      <Link href={NEW_INTEGRATION_KEY_PATH}>
        <Plus aria-hidden="true" data-icon="inline-start" />
        {children}
      </Link>
    </Button>
  );
}

function KeyName({ integrationKey }: { integrationKey: IntegrationKey }) {
  return (
    <Link href={integrationKeyPath(integrationKey.id)} className={`${NAME_LINK} self-start wrap-anywhere`}>
      {integrationKey.name}
    </Link>
  );
}

function KeyActions({
  integrationKey,
  canUpdate,
  canDelete,
  onRevoke,
}: {
  integrationKey: IntegrationKey;
  canUpdate: boolean;
  canDelete: boolean;
  onRevoke: (integrationKey: IntegrationKey) => void;
}) {
  return (
    <DropdownMenu>
      <DropdownMenuTrigger asChild>
        <Button
          type="button"
          variant="ghost"
          size="icon"
          aria-label={`Ações de ${integrationKey.name}`}
          className="max-md:size-11"
        >
          <MoreHorizontal aria-hidden="true" />
        </Button>
      </DropdownMenuTrigger>
      <DropdownMenuContent align="end" className="w-auto min-w-40">
        <DropdownMenuItem asChild className="max-md:min-h-11">
          <Link href={integrationKeyPath(integrationKey.id)}>{canUpdate ? "Editar" : "Ver"}</Link>
        </DropdownMenuItem>
        {canDelete ? (
          <>
            <DropdownMenuSeparator />
            <DropdownMenuItem
              variant="destructive"
              className="max-md:min-h-11"
              onSelect={() => onRevoke(integrationKey)}
            >
              Revogar
            </DropdownMenuItem>
          </>
        ) : null}
      </DropdownMenuContent>
    </DropdownMenu>
  );
}

function KeysList() {
  const canCreate = useCan("integration_key:create");
  const canUpdate = useCan("integration_key:update");
  const canDelete = useCan("integration_key:delete");
  const isOwner = useIsOwner();
  const [page, setPage] = useQueryState("pagina", parseAsPage.withDefault(1));
  const keys = useIntegrationKeys(page);
  const payKeys = isOwner ? (keys.data?.data ?? []).filter((key) => payPermissions(key.permissions).length > 0) : [];
  const names = useMemberNames(payKeys.length > 0);
  const [target, setTarget] = useState<IntegrationKey | null>(null);
  const [confirming, setConfirming] = useState(false);
  const [gone, setGone] = useState(false);

  if (isApiError(keys.error) && keys.error.status === 403) return <ForbiddenState />;

  const askRevoke = (integrationKey: IntegrationKey) => {
    setGone(false);
    setTarget(integrationKey);
    setConfirming(true);
  };

  const actions = (integrationKey: IntegrationKey) => (
    <KeyActions
      integrationKey={integrationKey}
      canUpdate={canUpdate}
      canDelete={canDelete}
      onRevoke={askRevoke}
    />
  );

  const payLines: AttentionLine[] = payKeys.map((integrationKey) => ({
    id: integrationKey.id,
    text: payKeyText(integrationKey, names.data),
    actions: (
      <AttentionButton asChild>
        <Link
          href={integrationKeyPath(integrationKey.id)}
          aria-label={`${PAY_KEYS_TEXTS.open} ${integrationKey.name}`}
        >
          {PAY_KEYS_TEXTS.open}
        </Link>
      </AttentionButton>
    ),
  }));
  if (payLines.length > 0) {
    if (names.isError) {
      payLines.push({
        id: "creators-failed",
        text: PAY_KEYS_TEXTS.creatorsFailed,
        actions: <AttentionButton onClick={() => void names.refetch()}>{PAY_KEYS_TEXTS.retry}</AttentionButton>,
      });
    }
    payLines.push({ id: "why", text: PAY_KEYS_TEXTS.why, actions: null });
  }

  const helper = createDataTableColumnHelper<IntegrationKey>();
  const columns = helper.columns([
    helper.display({
      id: "name",
      header: "Nome",
      meta: { className: "whitespace-normal" },
      cell: (info) => <KeyName integrationKey={info.row.original} />,
    }),
    helper.display({
      id: "ending",
      header: "Final da chave",
      cell: (info) => <KeyEnding lastFour={info.row.original.last_four} />,
    }),
    helper.display({
      id: "permissions",
      header: "Permissões",
      cell: (info) => permissionCountText(info.row.original.permissions.length),
    }),
    helper.display({
      id: "created",
      header: "Criada em",
      meta: { align: "right" },
      cell: (info) => <DateTime value={info.row.original.created_at} format="date" />,
    }),
    helper.display({
      id: "actions",
      header: "Ações",
      meta: { align: "right", hiddenHeader: true },
      cell: (info) => actions(info.row.original),
    }),
  ]);

  return (
    <div className="flex flex-col">
      <PageHeader
        title={INTEGRATION_KEYS_TITLE}
        description={DESCRIPTION}
        primaryAction={canCreate ? <CreateLink>Nova chave</CreateLink> : undefined}
      />
      <AttentionStrip title={payKeysTitle(payKeys.length)} lines={payLines} className="mb-4 wrap-anywhere" />
      {keys.isPending ? (
        <LoadingState rows={4} mobileRows={4} />
      ) : (
        <DataTable<IntegrationKey>
          caption={INTEGRATION_KEYS_TITLE}
          columns={columns}
          data={keys.data?.data}
          total={keys.data?.meta.total}
          getRowId={(integrationKey) => integrationKey.id}
          isPending={keys.isPending}
          isFetching={keys.isFetching}
          error={keys.error}
          onRetry={() => void keys.refetch()}
          empty={
            <EmptyState
              icon={KeyRound}
              title={EMPTY_TITLE}
              description={EMPTY_DESCRIPTION}
              action={canCreate ? <CreateLink>Criar chave</CreateLink> : undefined}
            />
          }
          mobileRow={(integrationKey) => (
            <div className="flex items-start justify-between gap-3">
              <div className="flex min-w-0 flex-col gap-1">
                <KeyName integrationKey={integrationKey} />
                <span className="text-sm text-muted-foreground">
                  Final da chave <KeyEnding lastFour={integrationKey.last_four} />
                </span>
                <span className="text-sm text-muted-foreground">
                  {permissionCountText(integrationKey.permissions.length)}
                </span>
                <DateTime
                  value={integrationKey.created_at}
                  format="date"
                  className="text-sm text-muted-foreground"
                />
              </div>
              {actions(integrationKey)}
            </div>
          )}
          pagination={{
            page,
            perPage: INTEGRATION_KEYS_PAGE_SIZE,
            pageSizes: PAGE_SIZES,
            onPageChange: (next) => void setPage(next > 1 ? next : null),
            onPerPageChange: () => undefined,
          }}
        />
      )}
      <RevokeKeyDialog
        target={target}
        open={confirming}
        onOpenChange={setConfirming}
        onRevoked={() => setGone(true)}
        onGone={() => setGone(true)}
        onCloseAutoFocus={(event) => {
          if (!gone) return;
          event.preventDefault();
          focusPageHeading();
        }}
      />
    </div>
  );
}

export function IntegrationKeysPage() {
  const canRead = useCan("integration_key:read");
  return canRead ? <KeysList /> : <ForbiddenState />;
}
