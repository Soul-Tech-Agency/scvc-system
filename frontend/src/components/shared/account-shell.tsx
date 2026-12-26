"use client";

import { useQueryClient } from "@tanstack/react-query";
import { usePathname, useRouter } from "next/navigation";
import { useEffect, useMemo, useRef, useState, useSyncExternalStore, type ReactNode } from "react";

import { AppShell } from "@/components/shared/app-shell";
import { BareShell } from "@/components/shared/bare-shell";
import { CertificateExpiryBanner } from "@/components/shared/certificate-expiry-banner";
import { COMPANIES_ERROR, CompanyPickerDialog } from "@/components/shared/company-picker-dialog";
import { CompanySwitcher } from "@/components/shared/company-switcher";
import { DefaultHarvestMenu } from "@/components/shared/default-harvest-menu";
import { ErrorAlert, ErrorState } from "@/components/shared/error-state";
import { LoadingState } from "@/components/shared/loading-state";
import { OpenClaudeButton } from "@/components/shared/open-claude-button";
import {
  CompanyGoneDialog,
  PurgeBanner,
  isCompanyGoneError,
  useWatchedCompany,
} from "@/components/shared/purge-banner";
import { ScaleReviewBanners } from "@/components/shared/scale-review-banners";
import { MAIN_CONTENT_ID } from "@/components/shared/skip-link";
import { UserMenu } from "@/components/shared/user-menu";
import {
  ActiveCompanyProvider,
  type ActiveCompany,
} from "@/lib/account/active-company-context";
import {
  forgetCompanyData,
  useLeaveActiveCompany,
  useSwitchActiveCompany,
} from "@/lib/account/company-choice";
import { useLogout } from "@/lib/account/end-session";
import { isAccountQuery } from "@/lib/account/keys";
import { wasPurgeBannerShown } from "@/lib/account/purge-watch";
import {
  useCompanies,
  useHasActiveExports,
  useHasRemovedCompanies,
  useMe,
  type Company,
} from "@/lib/account/queries";
import {
  clearActiveCompanyId,
  getActiveCompanyId as getStoredCompanyId,
  setActiveCompanyId,
  shareSessionUser,
  useActiveCompanyId,
} from "@/lib/active-company";
import { whenAddressSettles } from "@/lib/address-settled";
import { errorMessage } from "@/lib/api/api-error";
import {
  settleCompanyChoice,
  useCompanyChoiceRequested,
} from "@/lib/company-required";
import { purgeExpiredDrafts } from "@/lib/drafts";
import { isUnauthenticated } from "@/lib/query-client";
import { leavePage } from "@/lib/leaving";
import { isActiveHref } from "@/lib/navigation";
import { hasAnyPermission } from "@/lib/permissions";
import {
  ALWAYS_BARE_PATHS,
  ASSISTANT_ATTACH_PATH,
  CREATE_COMPANY_PATH,
  HOME_PATH,
  PICKER_PATH,
  PROFILE_PATH,
  SESSIONS_PATH,
  isTemplateImagePath,
} from "@/lib/routes";
import { blocksRequestsFrom, subscribeSessionGate } from "@/lib/session-gate";

export const BARE_WHEN_NO_COMPANY = [CREATE_COMPANY_PATH, PROFILE_PATH, SESSIONS_PATH] as const;

export function isAlwaysBare(pathname: string): boolean {
  return ALWAYS_BARE_PATHS.some((path) => isActiveHref(pathname, path)) || isTemplateImagePath(pathname);
}

function hasOwnCompany(pathname: string): boolean {
  return isActiveHref(pathname, ASSISTANT_ATTACH_PATH) || isTemplateImagePath(pathname);
}

const NO_MEMBERSHIP: ActiveCompany["membership"] = {
  member_id: null,
  role: "restricted",
  permissions: [],
};

export function pickerHref(location: { pathname: string; search: string }): string {
  const path = `${location.pathname}${location.search}`;
  if (path === HOME_PATH) return PICKER_PATH;
  return `${PICKER_PATH}?${new URLSearchParams({ retorno: path }).toString()}`;
}

export function ShellLoading() {
  return (
    <div className="flex min-h-svh flex-col">
      <div className="h-14 shrink-0 border-b" />
      <main id={MAIN_CONTENT_ID} className="flex-1 p-4 md:p-6">
        <LoadingState rows={4} mobileRows={4} />
      </main>
    </div>
  );
}

function ActiveFrame({
  active,
  companies,
  userId,
  userMenu,
  children,
}: {
  active: Company;
  companies: readonly Company[];
  userId: string;
  userMenu: ReactNode;
  children: ReactNode;
}) {
  const router = useRouter();
  const pathname = usePathname();
  const switchCompany = useSwitchActiveCompany();
  const leaveCompany = useLeaveActiveCompany();
  const showRemoved = useHasRemovedCompanies();
  const watched = useWatchedCompany(active, pathname);
  const { company, gone } = watched;
  const lost = !gone && isCompanyGoneError(watched.query.error);
  const leaving = useRef<string | null>(null);
  const [leftPath, setLeftPath] = useState<string | null>(null);

  if (leftPath !== null && leftPath !== pathname) setLeftPath(null);

  useEffect(() => {
    if (lost) leaveCompany(active.id);
  }, [lost, leaveCompany, active.id]);

  useEffect(
    () => () => {
      if (leaving.current) leaveCompany(leaving.current);
    },
    [leaveCompany],
  );

  const value = useMemo<ActiveCompany>(
    () => ({ company, membership: company.membership ?? NO_MEMBERSHIP, userId }),
    [company, userId],
  );
  const isOwner = value.membership.role === "owner";

  return (
    <ActiveCompanyProvider value={value}>
      <AppShell
        kind={company.kind}
        membership={value.membership}
        companySwitcher={
          <div className="flex min-w-0 items-center gap-1">
            <CompanySwitcher
              companies={companies}
              active={company}
              showRemoved={showRemoved}
              onChoose={(chosen) => {
                whenAddressSettles(() => {
                  setLeftPath(pathname === HOME_PATH ? null : pathname);
                  switchCompany(chosen.id);
                  router.push(HOME_PATH);
                });
              }}
            />
            <DefaultHarvestMenu />
          </div>
        }
        userMenu={
          <>
            {hasAnyPermission(value.membership) ? (
              <OpenClaudeButton key={company.id} company={company} isOwner={isOwner} />
            ) : null}
            {userMenu}
          </>
        }
        banner={
          <>
            <PurgeBanner company={company} canCancel={isOwner} />
            {isOwner ? <CertificateExpiryBanner /> : null}
            <ScaleReviewBanners kind={company.kind} membership={value.membership} />
          </>
        }
      >
        {leftPath === pathname ? <LoadingState /> : children}
        <p role="status" className="sr-only">
          {watched.announcement}
        </p>
        <CompanyGoneDialog
          open={gone}
          onChoose={() => {
            leaving.current = active.id;
            whenAddressSettles(() => router.replace(PICKER_PATH));
          }}
        />
      </AppShell>
    </ActiveCompanyProvider>
  );
}

function GoneCompanyFrame({ companyId, userMenu }: { companyId: string; userMenu: ReactNode }) {
  const router = useRouter();
  const queryClient = useQueryClient();
  return (
    <BareShell userMenu={userMenu}>
      <CompanyGoneDialog
        open
        onChoose={() => {
          if (getStoredCompanyId() === companyId) clearActiveCompanyId();
          forgetCompanyData(queryClient);
          whenAddressSettles(() => router.replace(PICKER_PATH));
        }}
      />
    </BareShell>
  );
}

export function AccountShell({ children }: { children: ReactNode }) {
  const pathname = usePathname();
  const router = useRouter();
  const queryClient = useQueryClient();
  const me = useMe();
  const companies = useCompanies();
  const logout = useLogout();
  const storedId = useActiveCompanyId();
  const choiceRequested = useCompanyChoiceRequested();
  const showExports = useHasActiveExports();
  const sessionEnded = useSyncExternalStore(
    subscribeSessionGate,
    () => blocksRequestsFrom(pathname),
    () => false,
  );

  const userId = me.data?.id;
  const list = companies.data;
  const active = list && storedId ? (list.find((company) => company.id === storedId) ?? null) : null;
  const staleStoredId = Boolean(list && storedId && !active);
  const goneId = staleStoredId && wasPurgeBannerShown(storedId) ? storedId : null;
  const isPicker = pathname === PICKER_PATH;
  const alwaysBare = isAlwaysBare(pathname);
  const allowsBare =
    isPicker || alwaysBare || (BARE_WHEN_NO_COMPANY as readonly string[]).includes(pathname);
  const needsPicker = Boolean(list) && !active && !allowsBare && !goneId;

  useEffect(() => {
    purgeExpiredDrafts();
  }, []);

  useEffect(() => {
    if (userId) shareSessionUser(userId);
  }, [userId]);

  useEffect(() => {
    if (staleStoredId && !goneId) clearActiveCompanyId();
  }, [staleStoredId, goneId]);

  useEffect(() => {
    if (!needsPicker) return;
    let waiting = true;
    whenAddressSettles(() => {
      if (waiting) router.replace(pickerHref(window.location));
    });
    return () => {
      waiting = false;
    };
  }, [needsPicker, router]);

  if (sessionEnded) return <ShellLoading />;
  if (me.isError) {
    return isUnauthenticated(me.error) ? (
      <ShellLoading />
    ) : (
      <main id={MAIN_CONTENT_ID} className="flex min-h-svh items-center justify-center p-4">
        <ErrorState onRetry={() => void me.refetch()} />
      </main>
    );
  }
  if (!me.data) return <ShellLoading />;

  const userMenu = (
    <UserMenu
      name={me.data.name}
      email={me.data.email}
      phone={me.data.phone}
      showExports={showExports}
      onSignOut={() => leavePage(() => logout.mutate())}
    />
  );

  const pickerDialog = (
    <CompanyPickerDialog
      open={choiceRequested}
      onOpenChange={(open) => {
        if (!open) settleCompanyChoice();
      }}
      companies={list}
      isPending={companies.isPending}
      error={companies.error}
      onRetry={() => void companies.refetch()}
      onChoose={(company) => {
        setActiveCompanyId(company.id);
        settleCompanyChoice();
        void queryClient.resetQueries({ predicate: (query) => !isAccountQuery(query.queryKey) });
      }}
    />
  );

  if (isPicker) {
    return (
      <BareShell userMenu={userMenu}>
        {children}
        {pickerDialog}
      </BareShell>
    );
  }

  if (alwaysBare) {
    return (
      <BareShell userMenu={userMenu} activeCompanyName={hasOwnCompany(pathname) ? null : (active?.name ?? null)}>
        {children}
        {pickerDialog}
      </BareShell>
    );
  }

  if (goneId) return <GoneCompanyFrame companyId={goneId} userMenu={userMenu} />;

  if (!list) {
    if (companies.isError && !isUnauthenticated(companies.error)) {
      return (
        <BareShell userMenu={userMenu}>
          {allowsBare ? (
            children
          ) : (
            <ErrorAlert
              message={`${COMPANIES_ERROR} ${errorMessage(companies.error)}`}
              onRetry={() => void companies.refetch()}
              className="mx-auto max-w-2xl"
            />
          )}
        </BareShell>
      );
    }
    return <ShellLoading />;
  }

  if (active) {
    return (
      <ActiveFrame active={active} companies={list} userId={me.data.id} userMenu={userMenu}>
        {children}
        {pickerDialog}
      </ActiveFrame>
    );
  }

  if (allowsBare) {
    return (
      <BareShell userMenu={userMenu}>
        {children}
        {pickerDialog}
      </BareShell>
    );
  }

  return <ShellLoading />;
}
