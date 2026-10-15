"use client";

import { Info } from "lucide-react";
import { useQueryState } from "nuqs";
import { useState } from "react";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import {
  DataTable,
  createDataTableColumnHelper,
} from "@/components/shared/data-table";
import { ErrorState } from "@/components/shared/error-state";
import { PageHeader } from "@/components/shared/page-header";
import { PendingButton } from "@/components/shared/pending-button";
import { SectionNav } from "@/components/shared/section-nav";
import { StatusBadge } from "@/components/shared/status-badge";
import { Button } from "@/components/ui/button";
import { useEndSession, useLogout } from "@/lib/account/end-session";
import { errorMessage, isApiError, isHandledByTheShell } from "@/lib/api/api-error";
import { EMPTY_VALUE, formatDateTime } from "@/lib/formatters";
import { parseAsPage } from "@/lib/list-params";
import { notify } from "@/lib/notify";
import { ACCOUNT_SECTION_LABEL, ACCOUNT_SECTION_LINKS } from "@/lib/routes";
import { UNKNOWN_DEVICE, deviceName } from "@/lib/user-agent";

import {
  SESSIONS_PAGE_SIZE,
  useRemoveAllSessions,
  useRemoveSession,
  useSessions,
  type Session,
} from "../api/sessions";

const PAGE_SIZES = [SESSIONS_PAGE_SIZE] as const;
const THIS_DEVICE = "Este dispositivo";

function DeviceCell({ session }: { session: Session }) {
  const name = deviceName(session.user_agent);
  return (
    <span className="flex flex-wrap items-center gap-2">
      <span
        className="wrap-anywhere"
        title={name === UNKNOWN_DEVICE ? (session.user_agent ?? undefined) : undefined}
      >
        {name}
      </span>
      {session.current ? <StatusBadge variant="info" icon={Info} label={THIS_DEVICE} /> : null}
    </span>
  );
}

function SessionAction({
  session,
  pending,
  onEnd,
}: {
  session: Session;
  pending: boolean;
  onEnd: (session: Session) => void;
}) {
  return (
    <PendingButton
      type="button"
      variant="outline"
      size="sm"
      pending={pending}
      pendingLabel="Encerrando…"
      aria-label={session.current ? undefined : `Encerrar a sessão de ${deviceName(session.user_agent)}`}
      onClick={() => onEnd(session)}
      className="max-md:h-11"
    >
      {session.current ? "Sair" : "Encerrar"}
    </PendingButton>
  );
}

export function SessionsPage() {
  const [page, setPage] = useQueryState("pagina", parseAsPage.withDefault(1));
  const sessions = useSessions(page);
  const removeSession = useRemoveSession();
  const removeAll = useRemoveAllSessions();
  const logout = useLogout();
  const endSession = useEndSession();
  const [confirmingAll, setConfirmingAll] = useState(false);
  const [ending, setEnding] = useState<string | null>(null);

  const end = async (session: Session) => {
    if (session.current) {
      logout.mutate();
      return;
    }
    setEnding(session.id);
    try {
      await removeSession.mutateAsync(session.id);
      notify.success("Sessão encerrada.");
    } catch (error) {
      if (isApiError(error) && error.status === 404) {
        notify.info("Essa sessão já tinha terminado.");
        void sessions.refetch();
      } else if (!isHandledByTheShell(error)) {
        notify.error(errorMessage(error));
      }
    } finally {
      setEnding(null);
    }
  };

  const isEnding = (session: Session) =>
    session.current ? logout.isPending : ending === session.id;

  const helper = createDataTableColumnHelper<Session>();
  const columns = helper.columns([
    helper.display({
      id: "device",
      header: "Dispositivo",
      meta: { className: "whitespace-normal" },
      cell: (info) => <DeviceCell session={info.row.original} />,
    }),
    helper.display({
      id: "ip",
      header: "Endereço de IP",
      meta: { className: "tabular-nums whitespace-normal wrap-anywhere" },
      cell: (info) => info.row.original.ip ?? EMPTY_VALUE,
    }),
    helper.display({
      id: "created",
      header: "Entrou em",
      meta: { align: "right" },
      cell: (info) => formatDateTime(info.row.original.created_at),
    }),
    helper.display({
      id: "expires",
      header: "Expira em",
      meta: { align: "right" },
      cell: (info) => formatDateTime(info.row.original.expires_at),
    }),
    helper.display({
      id: "actions",
      header: "Ações",
      meta: { align: "right", hiddenHeader: true },
      cell: (info) => (
        <SessionAction
          session={info.row.original}
          pending={isEnding(info.row.original)}
          onEnd={(session) => void end(session)}
        />
      ),
    }),
  ]);

  const rows = sessions.data?.data;
  const total = sessions.data?.meta.total;
  const onlyThisDevice = total === 1 && rows?.[0]?.current === true;

  return (
    <div className="flex flex-col">
      <PageHeader
        title="Minhas sessões"
        primaryAction={
          <Button type="button" variant="outline" onClick={() => setConfirmingAll(true)}>
            Sair de todos os dispositivos
          </Button>
        }
      />
      <SectionNav label={ACCOUNT_SECTION_LABEL} links={ACCOUNT_SECTION_LINKS} />
      <p className="mb-6 max-w-prose text-muted-foreground">
        Aparelhos e navegadores em que você entrou. Encerre os que você não reconhece. Cada
        sessão vale por 30 dias.
      </p>
      <DataTable<Session>
        caption="Suas sessões ativas"
        columns={columns}
        data={rows}
        total={total}
        getRowId={(session) => session.id}
        isPending={sessions.isPending}
        isFetching={sessions.isFetching}
        error={sessions.error}
        onRetry={() => void sessions.refetch()}
        empty={<ErrorState headingLevel={2} onRetry={() => void sessions.refetch()} />}
        mobileRow={(session) => (
          <div className="flex items-start justify-between gap-3">
            <div className="flex min-w-0 flex-col gap-1">
              <DeviceCell session={session} />
              <span className="text-sm text-muted-foreground tabular-nums wrap-anywhere">
                {session.ip ?? EMPTY_VALUE}
              </span>
              <span className="text-sm text-muted-foreground tabular-nums">
                Entrou em {formatDateTime(session.created_at)}
              </span>
              <span className="text-sm text-muted-foreground tabular-nums">
                Expira em {formatDateTime(session.expires_at)}
              </span>
            </div>
            <SessionAction
              session={session}
              pending={isEnding(session)}
              onEnd={(chosen) => void end(chosen)}
            />
          </div>
        )}
        pagination={{
          page,
          perPage: SESSIONS_PAGE_SIZE,
          pageSizes: PAGE_SIZES,
          onPageChange: (next) => void setPage(next > 1 ? next : null),
          onPerPageChange: () => undefined,
        }}
      />
      {onlyThisDevice ? (
        <p className="mt-3 text-sm text-muted-foreground">Você só está conectado neste aparelho.</p>
      ) : null}
      <ConfirmDialog
        open={confirmingAll}
        onOpenChange={setConfirmingAll}
        title="Sair de todos os dispositivos?"
        description="Você será desconectado aqui e em todos os outros aparelhos. Para entrar de novo, vai precisar de um código novo."
        confirmLabel="Sair de todos"
        pendingLabel="Saindo…"
        variant="default"
        onConfirm={async () => {
          await removeAll.mutateAsync();
          endSession();
        }}
      />
    </div>
  );
}
