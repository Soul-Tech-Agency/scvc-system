"use client";

import {
  useMutationState,
  useQuery,
  useQueryClient,
  type QueryKey,
} from "@tanstack/react-query";
import { TriangleAlert } from "lucide-react";
import { useEffect, useState } from "react";

import { CancelPurgeDialog } from "@/components/shared/cancel-purge-dialog";
import { BANNER_ACTION_CLASSES, ShellBanner } from "@/components/shared/shell-banner";
import {
  AlertDialog,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
} from "@/components/ui/alert-dialog";
import { Button } from "@/components/ui/button";
import { companyKeys } from "@/lib/account/keys";
import { forgetPurgeBanner, markPurgeBannerShown } from "@/lib/account/purge-watch";
import { companyQueryOptions, type Company } from "@/lib/account/queries";
import { isApiError } from "@/lib/api/api-error";
import { formatDate, formatTime } from "@/lib/formatters";
import { companyPurgeKeys } from "@/lib/records/company-purge";
import { useWaitWindow, type WaitWindow } from "@/lib/wait-window";

export const PURGE_BANNER_ACTION = "Cancelar o pedido";
export const PURGE_BANNER_ACTION_NAME = "Cancelar o pedido para apagar a companhia";
export const PURGE_CANCELED_STATUS = "O pedido para apagar a companhia foi cancelado.";
export const COMPANY_GONE_TEXTS = {
  title: "A companhia saiu do ar",
  description:
    "O prazo de 24 horas terminou. Ninguém mais abre esta companhia. Os dados vão para o dono que pediu, em um arquivo .zip.",
  action: "Escolher outra companhia",
} as const;
export const PURGE_DUE_WINDOW: WaitWindow = { intervalMs: 20_000, maxTries: 10 };

const LONGEST_TIMEOUT_MS = 2_147_483_647;

export function purgeBannerText(purgeAt: string): string {
  return `Esta companhia será apagada em ${formatDate(purgeAt)} às ${formatTime(purgeAt)}.`;
}

export function scheduledPurgeAt(company: Company | undefined): string | null {
  return company?.purge?.status === "scheduled" ? company.purge.purge_at : null;
}

export function isCompanyGoneError(error: unknown): boolean {
  return isApiError(error) && (error.status === 403 || error.status === 404);
}

export function PurgeBanner({
  company,
  canCancel,
}: {
  company: Company;
  canCancel: boolean;
}) {
  const [open, setOpen] = useState(false);
  const purgeAt = scheduledPurgeAt(company);
  if (!purgeAt) return null;

  return (
    <>
      <ShellBanner
        variant="warning"
        icon={TriangleAlert}
        action={
          canCancel ? (
            <Button
              type="button"
              variant="outline"
              size="sm"
              aria-label={PURGE_BANNER_ACTION_NAME}
              className={BANNER_ACTION_CLASSES}
              onClick={() => setOpen(true)}
            >
              {PURGE_BANNER_ACTION}
            </Button>
          ) : null
        }
      >
        {purgeBannerText(purgeAt)}
      </ShellBanner>
      {canCancel ? (
        <CancelPurgeDialog
          open={open}
          onOpenChange={setOpen}
          target={{ kind: "active", companyId: company.id }}
          companyName={company.name}
        />
      ) : null}
    </>
  );
}

export function CompanyGoneDialog({
  open,
  onChoose,
}: {
  open: boolean;
  onChoose: () => void;
}) {
  return (
    <AlertDialog open={open}>
      <AlertDialogContent onEscapeKeyDown={(event) => event.preventDefault()}>
        <AlertDialogHeader>
          <AlertDialogTitle>{COMPANY_GONE_TEXTS.title}</AlertDialogTitle>
          <AlertDialogDescription>{COMPANY_GONE_TEXTS.description}</AlertDialogDescription>
        </AlertDialogHeader>
        <AlertDialogFooter>
          <Button type="button" autoFocus onClick={onChoose} className="max-sm:h-11">
            {COMPANY_GONE_TEXTS.action}
          </Button>
        </AlertDialogFooter>
      </AlertDialogContent>
    </AlertDialog>
  );
}

function usePurgeTimer(purgeAt: string | null, onDue: (purgeAt: string) => void): void {
  useEffect(() => {
    if (!purgeAt) return;
    const deadline = Date.parse(purgeAt);
    let timer = 0;
    const schedule = () => {
      const remaining = deadline - Date.now();
      if (remaining <= 0) {
        onDue(purgeAt);
        return;
      }
      timer = window.setTimeout(schedule, Math.min(remaining, LONGEST_TIMEOUT_MS));
    };
    timer = window.setTimeout(schedule, 0);
    return () => window.clearTimeout(timer);
  }, [purgeAt, onDue]);
}

function sameKey(left: QueryKey, right: QueryKey): boolean {
  return left.length === right.length && left.every((part, index) => part === right[index]);
}

export function useWatchedCompany(active: Company, pathname: string) {
  const queryClient = useQueryClient();
  const wait = useWaitWindow(PURGE_DUE_WINDOW);
  const [dueAt, setDueAt] = useState<string | null>(null);
  const query = useQuery({
    ...companyQueryOptions(active.id),
    placeholderData: active,
    refetchInterval: wait.refetchWhile((data: Company) => {
      const at = scheduledPurgeAt(data);
      return at !== null && at === dueAt;
    }),
  });
  const company = query.data ?? active;
  const purgeAt = scheduledPurgeAt(company);
  const due = purgeAt !== null && purgeAt === dueAt;
  const { refetch } = query;
  const { restart } = wait;

  usePurgeTimer(purgeAt, setDueAt);

  const [shownFor, setShownFor] = useState<string | null>(null);
  const [lastPurgeAt, setLastPurgeAt] = useState<string | null>(purgeAt);
  const [announcement, setAnnouncement] = useState("");
  const localCancels = useMutationState({
    filters: { mutationKey: companyPurgeKeys.cancel({ kind: "active", companyId: company.id }) },
  }).length;
  const [cancelsSeen, setCancelsSeen] = useState(localCancels);

  if (purgeAt && shownFor !== company.id) setShownFor(company.id);
  if (purgeAt !== lastPurgeAt) {
    setLastPurgeAt(purgeAt);
    if (purgeAt) setAnnouncement("");
    else if (lastPurgeAt) {
      setShownFor(null);
      setAnnouncement(localCancels > cancelsSeen ? "" : PURGE_CANCELED_STATUS);
      setCancelsSeen(localCancels);
    }
  }

  const bannerShown = shownFor === company.id;
  const gone = bannerShown && isCompanyGoneError(query.error);

  useEffect(() => {
    if (bannerShown) markPurgeBannerShown(company.id);
    else forgetPurgeBanner(company.id);
  }, [bannerShown, company.id]);

  useEffect(() => {
    if (!bannerShown || !due) return;
    return queryClient.getQueryCache().subscribe((event) => {
      if (event.type !== "updated" || event.action.type !== "error") return;
      if (!isCompanyGoneError(event.action.error)) return;
      if (sameKey(event.query.queryKey, companyKeys.detail(active.id))) return;
      void refetch();
    });
  }, [bannerShown, due, queryClient, active.id, refetch]);

  useEffect(() => {
    if (!due) return;
    restart();
    void refetch();
  }, [due, pathname, restart, refetch]);

  return { company, query, bannerShown, gone, announcement };
}
