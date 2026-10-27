"use client";

import { parseISO } from "date-fns";
import { Bot, Info } from "lucide-react";
import Link from "next/link";
import { parseAsStringLiteral, useQueryState } from "nuqs";
import { useRef, useState } from "react";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { DataTable, createDataTableColumnHelper } from "@/components/shared/data-table";
import { EmptyState } from "@/components/shared/empty-state";
import { DateTime } from "@/components/shared/formatted-values";
import { LoadingState } from "@/components/shared/loading-state";
import { PageHeader } from "@/components/shared/page-header";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { useActiveCompany } from "@/lib/account/active-company-context";
import { useMe } from "@/lib/account/queries";
import { isApiError } from "@/lib/api/api-error";
import type { AssistantConnection, AssistantConnectionView } from "@/lib/assistant-connections";
import { APP_NAME } from "@/lib/brand";
import { focusPageHeading } from "@/lib/focus-page-heading";
import { formatDate, formatDateTime, formatTime, toCalendarDate } from "@/lib/formatters";
import { notify } from "@/lib/notify";
import { COMPANY_SETTINGS_PATH } from "@/lib/routes";
import { useNow } from "@/lib/use-now";

import {
  useAssistantConnections,
  useMemberNames,
  useRevokeAssistantConnection,
} from "../api/assistant";

export const CONNECTIONS_TITLE = "Assistentes conectados";
export const REVOKED_TEXT = "Assistente revogado.";
export const ALREADY_REVOKED_TEXT = "Esse assistente já tinha sido revogado.";
export const DISABLED_TEXT = "O assistente está desativado nesta companhia. Nenhuma conexão funciona.";
export const NEVER_USED_TEXT = "Nunca usado";

const DESCRIPTION = "Assistentes de IA que trabalham nesta companhia com o acesso de um membro.";
const VIEWS = ["meus", "companhia"] as const;
const DAY_MS = 86_400_000;
const SCOPE_LABELS: Record<string, string> = { read: "Somente consultar" };

export function scopeLabel(scope: string): string {
  return SCOPE_LABELS[scope] ?? scope;
}

export function lastUsedText(value: string, now: number): string {
  const day = toCalendarDate(parseISO(value));
  if (day === toCalendarDate(new Date(now))) return `Hoje, ${formatTime(value)}`;
  if (day === toCalendarDate(new Date(now - DAY_MS))) return `Ontem, ${formatTime(value)}`;
  return formatDateTime(value);
}

function LastUsed({ value }: { value: string | null }) {
  const now = useNow();
  if (!value) return <span className="text-muted-foreground">{NEVER_USED_TEXT}</span>;
  return (
    <time dateTime={value} title={formatDateTime(value)} className="tabular-nums">
      <span aria-hidden="true">{lastUsedText(value, now)}</span>
      <span className="sr-only">{formatDateTime(value)}</span>
    </time>
  );
}

type Row = AssistantConnection & { memberName: string | null; own: boolean };

function revokeName(row: Row): string {
  return row.own
    ? `Revogar o assistente ${row.client_name}, conectado em ${formatDate(row.created_at)}`
    : `Revogar o assistente de ${row.memberName ?? "membro"}`;
}

function RevokeButton({ row, onRevoke }: { row: Row; onRevoke: (row: Row) => void }) {
  return (
    <Button
      type="button"
      variant="outline"
      size="sm"
      data-revoke={row.id}
      aria-label={revokeName(row)}
      className="max-md:h-11"
      onClick={() => onRevoke(row)}
    >
      Revogar
    </Button>
  );
}

function Connections({ view, isOwner }: { view: AssistantConnectionView; isOwner: boolean }) {
  const active = useActiveCompany();
  const me = useMe();
  const companyView = view === "company";
  const connections = useAssistantConnections(view);
  const names = useMemberNames(companyView);
  const revoke = useRevokeAssistantConnection();
  const [target, setTarget] = useState<Row | null>(null);
  const [confirming, setConfirming] = useState(false);
  const nextFocus = useRef<string | null>(null);
  const companyName = active?.company.name ?? "";
  const enabled = active?.company.assistant_enabled ?? true;
  const myId = me.data?.id;

  const rows: Row[] | undefined = connections.data?.data.map((connection) => ({
    ...connection,
    own: connection.user_id === myId,
    memberName: names.data?.get(connection.user_id) ?? null,
  })).sort((a, b) => (b.last_used_at ?? "").localeCompare(a.last_used_at ?? ""));

  const askRevoke = (row: Row) => {
    const ids = rows?.map((item) => item.id) ?? [];
    const index = ids.indexOf(row.id);
    nextFocus.current = ids[index + 1] ?? ids[index - 1] ?? null;
    setTarget(row);
    setConfirming(true);
  };

  const helper = createDataTableColumnHelper<Row>();
  const columns = helper.columns([
    helper.display({ id: "client", header: "Assistente", cell: (info) => info.row.original.client_name }),
    ...(companyView
      ? [
          helper.display({
            id: "member",
            header: "Membro",
            meta: { className: "whitespace-normal" },
            cell: (info) => (info.row.original.own ? "Você" : (info.row.original.memberName ?? "—")),
          }),
        ]
      : []),
    helper.display({
      id: "scope",
      header: "Pode",
      cell: (info) => <Badge variant="outline">{scopeLabel(info.row.original.scope)}</Badge>,
    }),
    helper.display({
      id: "created",
      header: "Conectado em",
      meta: { align: "right" },
      cell: (info) => <DateTime value={info.row.original.created_at} format="date" />,
    }),
    helper.display({
      id: "last_used",
      header: "Último uso",
      meta: { align: "right" },
      cell: (info) => <LastUsed value={info.row.original.last_used_at} />,
    }),
    helper.display({
      id: "actions",
      header: "Ações",
      meta: { align: "right", hiddenHeader: true },
      cell: (info) => <RevokeButton row={info.row.original} onRevoke={askRevoke} />,
    }),
  ]);

  const emptyText = !enabled
    ? "Nenhum assistente conectado."
    : companyView
      ? "Nenhum membro conectou um assistente nesta companhia."
      : `Para conectar, abra o Claude, adicione o ${APP_NAME} e escolha esta companhia.`;

  const title = target && !target.own ? `Revogar o assistente de ${target.memberName ?? "membro"}?` : "Revogar o assistente?";
  const description = target
    ? `O ${target.client_name} perde o acesso à ${companyName} na hora. Para voltar, é preciso conectar de novo no Claude.${
        target.own ? "" : ` O assistente de ${target.memberName ?? "membro"} para de funcionar.`
      }`
    : "";

  return (
    <div className="flex flex-col gap-4">
      {!enabled ? (
        <Alert variant="info" role="status">
          <Info aria-hidden="true" />
          <AlertDescription className="flex flex-col items-start gap-2">
            <p>{DISABLED_TEXT}</p>
            {isOwner ? (
              <Link href={COMPANY_SETTINGS_PATH} className="font-medium underline underline-offset-4">
                Ativar em Dados da companhia
              </Link>
            ) : null}
          </AlertDescription>
        </Alert>
      ) : null}
      {connections.isPending ? (
        <LoadingState rows={3} mobileRows={3} />
      ) : (
        <DataTable<Row>
          caption={companyView ? "Assistentes conectados à companhia" : "Seus assistentes conectados"}
          columns={columns}
          data={rows}
          total={connections.data?.meta.total}
          getRowId={(row) => row.id}
          isPending={connections.isPending}
          isFetching={connections.isFetching}
          error={connections.error}
          onRetry={() => void connections.refetch()}
          empty={
            <EmptyState
              icon={Bot}
              title="Nenhum assistente conectado"
              description={emptyText}
            />
          }
          mobileRow={(row) => (
            <div className="flex items-start justify-between gap-3">
              <div className="flex min-w-0 flex-col gap-1">
                <span className="flex flex-wrap items-center gap-2 font-medium">
                  {row.client_name}
                  <Badge variant="outline">{scopeLabel(row.scope)}</Badge>
                </span>
                {companyView ? (
                  <span className="text-sm text-muted-foreground">
                    {row.own ? "Você" : (row.memberName ?? "—")}
                  </span>
                ) : null}
                <span className="text-sm text-muted-foreground">
                  Conectado em <DateTime value={row.created_at} format="date" />
                </span>
                <span className="text-sm text-muted-foreground">
                  Último uso: <LastUsed value={row.last_used_at} />
                </span>
              </div>
              <RevokeButton row={row} onRevoke={askRevoke} />
            </div>
          )}
        />
      )}
      <ConfirmDialog
        open={confirming && target !== null}
        onOpenChange={setConfirming}
        title={title}
        description={description}
        confirmLabel="Revogar"
        pendingLabel="Revogando…"
        codes={["forbidden"]}
        onConfirm={async () => {
          if (!target) return;
          try {
            await revoke.mutateAsync(target.id);
          } catch (error) {
            if (!isApiError(error) || error.status !== 404) throw error;
            notify.info(ALREADY_REVOKED_TEXT);
            return;
          }
          notify.success(REVOKED_TEXT);
        }}
        onCloseAutoFocus={(event) => {
          if (!revoke.isSuccess && !revoke.isError) return;
          event.preventDefault();
          const next = nextFocus.current
            ? document.querySelector<HTMLElement>(`[data-revoke="${nextFocus.current}"]`)
            : null;
          if (next) next.focus();
          else focusPageHeading();
          revoke.reset();
        }}
      />
    </div>
  );
}

export function AssistantConnectionsPage() {
  const active = useActiveCompany();
  const isOwner = active?.membership.role === "owner";
  const [tab, setTab] = useQueryState("ver", parseAsStringLiteral(VIEWS).withDefault("meus"));
  const view: AssistantConnectionView = isOwner && tab === "companhia" ? "company" : "own";

  return (
    <div className="flex flex-col gap-4">
      <PageHeader title={CONNECTIONS_TITLE} description={DESCRIPTION} />
      {isOwner ? (
        <Tabs
          value={view === "company" ? "companhia" : "meus"}
          onValueChange={(value) => void setTab(value === "companhia" ? "companhia" : null)}
          className="gap-4"
        >
          <TabsList className="max-sm:h-11 max-sm:w-full">
            <TabsTrigger value="meus">Meus</TabsTrigger>
            <TabsTrigger value="companhia">Da companhia</TabsTrigger>
          </TabsList>
          <TabsContent value="meus">
            <Connections view="own" isOwner />
          </TabsContent>
          <TabsContent value="companhia">
            <Connections view="company" isOwner />
          </TabsContent>
        </Tabs>
      ) : (
        <Connections view="own" isOwner={false} />
      )}
    </div>
  );
}
