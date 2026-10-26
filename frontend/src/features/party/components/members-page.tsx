"use client";

import { Info, MoreHorizontal, Plus, Users } from "lucide-react";
import Link from "next/link";
import { useState } from "react";

import { RoleBadge } from "@/components/shared/company-badges";
import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { DataTable, createDataTableColumnHelper } from "@/components/shared/data-table";
import { EmptyState } from "@/components/shared/empty-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { Phone } from "@/components/shared/formatted-values";
import { LoadingState } from "@/components/shared/loading-state";
import { PageHeader } from "@/components/shared/page-header";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import { useActiveCompany, useCan } from "@/lib/account/active-company-context";
import { isApiError } from "@/lib/api/api-error";
import { usePaginationParams } from "@/lib/list-params";
import { focusPageHeading } from "@/lib/focus-page-heading";
import { notify } from "@/lib/notify";
import { hasPermission } from "@/lib/permissions";

import { useLeaveCompany } from "../api/companies";
import { useMembers, useRemoveMember, type Member } from "../api/members";
import { useExitAfterLeaving } from "./company-settings";
import {
  NEW_MEMBER_PATH,
  memberCountText,
  memberPath,
  permissionCountText,
} from "./member-labels";
import { NoEmail } from "./no-email";

export const MEMBERS_TITLE = "Membros";
const SELF_LABEL = "Você";

type RowAccess = { isSelf: boolean; canEdit: boolean; canRemove: boolean };

function useRowAccess(): (member: Member) => RowAccess {
  const membership = useActiveCompany()?.membership;
  const isOwner = membership?.role === "owner";
  const canUpdate = hasPermission(membership, "member:update");
  const canDelete = hasPermission(membership, "member:delete");
  const viewerId = membership?.member_id ?? null;
  return (member) => {
    const untouchable = !isOwner && member.role === "owner";
    const isSelf = member.id === viewerId;
    return {
      isSelf,
      canEdit: canUpdate && !untouchable,
      canRemove: canDelete && !isSelf && !untouchable,
    };
  };
}

const NAME_LINK =
  "rounded-sm font-medium underline decoration-muted-foreground underline-offset-4 hover:decoration-foreground focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background focus-visible:outline-none";

function MemberName({ member, access }: { member: Member; access: RowAccess }) {
  return (
    <span className="flex flex-wrap items-center gap-2">
      {access.canEdit ? (
        <Link href={memberPath(member.id)} className={NAME_LINK}>
          {member.name}
        </Link>
      ) : (
        <span className="font-medium">{member.name}</span>
      )}
      {access.isSelf ? <Badge variant="outline">{SELF_LABEL}</Badge> : null}
    </span>
  );
}

function MemberActions({
  member,
  access,
  onRemove,
  onLeave,
}: {
  member: Member;
  access: RowAccess;
  onRemove: (member: Member) => void;
  onLeave: () => void;
}) {
  if (!access.canEdit && !access.canRemove && !access.isSelf) return null;
  const hasEnd = access.canRemove || access.isSelf;
  return (
    <DropdownMenu>
      <DropdownMenuTrigger asChild>
        <Button
          type="button"
          variant="ghost"
          size="icon"
          aria-label={`Ações de ${member.name}`}
          className="max-md:size-11"
        >
          <MoreHorizontal aria-hidden="true" />
        </Button>
      </DropdownMenuTrigger>
      <DropdownMenuContent align="end" className="w-auto">
        {access.canEdit ? (
          <DropdownMenuItem asChild className="max-md:min-h-11">
            <Link href={memberPath(member.id)}>Editar</Link>
          </DropdownMenuItem>
        ) : null}
        {access.canEdit && hasEnd ? <DropdownMenuSeparator /> : null}
        {access.canRemove ? (
          <DropdownMenuItem
            variant="destructive"
            className="max-md:min-h-11"
            onSelect={() => onRemove(member)}
          >
            Remover
          </DropdownMenuItem>
        ) : null}
        {access.isSelf ? (
          <DropdownMenuItem variant="destructive" className="max-md:min-h-11" onSelect={onLeave}>
            Deixar a companhia
          </DropdownMenuItem>
        ) : null}
      </DropdownMenuContent>
    </DropdownMenu>
  );
}

function MembersList() {
  const active = useActiveCompany();
  const canCreate = useCan("member:create");
  const rowAccess = useRowAccess();
  const pagination = usePaginationParams();
  const members = useMembers(pagination.apiParams);
  const remove = useRemoveMember();
  const companyId = active?.company.id ?? "";
  const companyName = active?.company.name ?? "";
  const memberId = active?.membership.member_id ?? null;
  const leave = useLeaveCompany(companyId);
  const exit = useExitAfterLeaving();
  const [target, setTarget] = useState<Member | null>(null);
  const [removing, setRemoving] = useState(false);
  const [leaving, setLeaving] = useState(false);
  const [removed, setRemoved] = useState(false);

  if (isApiError(members.error) && members.error.status === 403) {
    return <ForbiddenState />;
  }

  const rows = members.data?.data;
  const total = members.data?.meta.total;
  const onlyViewer = total === 1 && rows?.length === 1 && rows[0]?.id === memberId;

  const askRemoval = (member: Member) => {
    setTarget(member);
    setRemoved(false);
    setRemoving(true);
  };

  const helper = createDataTableColumnHelper<Member>();
  const columns = helper.columns([
    helper.display({
      id: "name",
      header: "Nome",
      meta: { className: "whitespace-normal" },
      cell: (info) => (
        <MemberName member={info.row.original} access={rowAccess(info.row.original)} />
      ),
    }),
    helper.display({
      id: "email",
      header: "E-mail",
      meta: { className: "whitespace-normal wrap-anywhere" },
      cell: (info) => info.row.original.email ?? <NoEmail />,
    }),
    helper.display({
      id: "phone",
      header: "Celular",
      cell: (info) => <Phone value={info.row.original.phone} />,
    }),
    helper.display({
      id: "role",
      header: "Perfil",
      cell: (info) => <RoleBadge role={info.row.original.role} />,
    }),
    helper.display({
      id: "permissions",
      header: "Permissões",
      cell: (info) =>
        permissionCountText(info.row.original.role, info.row.original.permissions),
    }),
    helper.display({
      id: "actions",
      header: "Ações",
      meta: { align: "right", hiddenHeader: true },
      cell: (info) => (
        <MemberActions
          member={info.row.original}
          access={rowAccess(info.row.original)}
          onRemove={askRemoval}
          onLeave={() => setLeaving(true)}
        />
      ),
    }),
  ]);

  const addButton = (
    <Button asChild>
      <Link href={NEW_MEMBER_PATH}>
        <Plus aria-hidden="true" data-icon="inline-start" />
        Adicionar membro
      </Link>
    </Button>
  );

  return (
    <div className="flex flex-col">
      <PageHeader
        title={MEMBERS_TITLE}
        count={total === undefined ? undefined : memberCountText(total)}
        primaryAction={canCreate ? addButton : undefined}
      />
      {onlyViewer ? (
        <Alert variant="info" role="status" className="mb-6">
          <Info aria-hidden="true" />
          <AlertDescription className="flex flex-col items-start gap-3">
            <p>Você é o único membro. Adicione quem trabalha com você.</p>
            {canCreate ? (
              <Button asChild variant="outline" className="text-foreground">
                <Link href={NEW_MEMBER_PATH}>Adicionar membro</Link>
              </Button>
            ) : null}
          </AlertDescription>
        </Alert>
      ) : null}
      {members.isPending ? (
        <LoadingState rows={5} mobileRows={5} />
      ) : (
        <DataTable<Member>
          caption="Lista de membros"
          columns={columns}
          data={rows}
          total={total}
          getRowId={(member) => member.id}
          isPending={members.isPending}
          isFetching={members.isFetching}
          error={members.error}
          onRetry={() => void members.refetch()}
          empty={<EmptyState icon={Users} title="Nenhum membro" description={null} />}
          mobileRow={(member) => {
            const access = rowAccess(member);
            return (
              <div className="flex items-start justify-between gap-3">
                <div className="flex min-w-0 flex-col gap-1">
                  <MemberName member={member} access={access} />
                  {member.email === null ? null : (
                    <span className="text-sm wrap-anywhere text-muted-foreground">{member.email}</span>
                  )}
                  <Phone value={member.phone} className="text-sm text-muted-foreground" />
                  <span className="flex flex-wrap items-center gap-2 text-sm">
                    <RoleBadge role={member.role} />
                    {permissionCountText(member.role, member.permissions)}
                  </span>
                </div>
                <MemberActions
                  member={member}
                  access={access}
                  onRemove={askRemoval}
                  onLeave={() => setLeaving(true)}
                />
              </div>
            );
          }}
          pagination={{
            page: pagination.page,
            perPage: pagination.perPage,
            onPageChange: pagination.setPage,
            onPerPageChange: pagination.setPerPage,
          }}
        />
      )}
      <ConfirmDialog
        open={removing}
        onOpenChange={setRemoving}
        title={`Remover ${target?.name ?? ""} da companhia?`}
        description={`${target?.name ?? ""} perde o acesso à companhia na hora. A conta da pessoa continua existindo.`}
        confirmLabel="Remover"
        pendingLabel="Removendo…"
        blockingCodes={{ last_owner: "Torne outra pessoa dona antes." }}
        onCloseAutoFocus={(event) => {
          if (!removed) return;
          event.preventDefault();
          focusPageHeading();
        }}
        onConfirm={async () => {
          if (!target) return;
          await remove.mutateAsync(target.id);
          setRemoved(true);
          notify.success("Membro removido.");
        }}
      />
      <ConfirmDialog
        open={leaving}
        onOpenChange={setLeaving}
        title={`Deixar a companhia ${companyName}?`}
        description="Você perde o acesso a ela. Para voltar, um dono precisa adicionar você de novo."
        confirmLabel="Deixar a companhia"
        pendingLabel="Saindo…"
        blockingCodes={{ last_owner: "Torne outra pessoa dona antes, ou apague a companhia." }}
        onConfirm={async () => {
          if (!memberId) return;
          await leave.mutateAsync(memberId);
          notify.success(`Você deixou ${companyName}.`);
          exit(companyId);
        }}
      />
    </div>
  );
}

export function MembersPage() {
  const canRead = useCan("member:read");
  if (!canRead) return <ForbiddenState />;
  return <MembersList />;
}
