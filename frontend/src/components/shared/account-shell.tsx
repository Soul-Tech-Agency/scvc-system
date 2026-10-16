"use client";

import { useQuery, useQueryClient } from "@tanstack/react-query";
import { usePathname, useRouter } from "next/navigation";
import { useEffect, useMemo, type ReactNode } from "react";

import { AppShell } from "@/components/shared/app-shell";
import { BareShell } from "@/components/shared/bare-shell";
import { COMPANIES_ERROR, CompanyPickerDialog } from "@/components/shared/company-picker-dialog";
import { CompanySwitcher } from "@/components/shared/company-switcher";
import { ErrorAlert, ErrorState } from "@/components/shared/error-state";
import { LoadingState } from "@/components/shared/loading-state";
import { MAIN_CONTENT_ID } from "@/components/shared/skip-link";
import { UserMenu } from "@/components/shared/user-menu";
import {
  ActiveCompanyProvider,
  type ActiveCompany,
} from "@/lib/account/active-company-context";
import {
  useLeaveActiveCompany,
  useSwitchActiveCompany,
} from "@/lib/account/company-choice";
import { useLogout } from "@/lib/account/end-session";
import { isAccountQuery } from "@/lib/account/keys";
import {
  companyQueryOptions,
  useCompanies,
  useMe,
  type Company,
} from "@/lib/account/queries";
import {
  clearActiveCompanyId,
  setActiveCompanyId,
  useActiveCompanyId,
} from "@/lib/active-company";
import { errorMessage, isApiError } from "@/lib/api/api-error";
import {
  settleCompanyChoice,
  useCompanyChoiceRequested,
} from "@/lib/company-required";
import { isUnauthenticated } from "@/lib/query-client";
import {
  CREATE_COMPANY_PATH,
  HOME_PATH,
  PICKER_PATH,
  PROFILE_PATH,
  SESSIONS_PATH,
} from "@/lib/routes";

export const BARE_WHEN_NO_COMPANY = [CREATE_COMPANY_PATH, PROFILE_PATH, SESSIONS_PATH] as const;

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
  userMenu,
  children,
}: {
  active: Company;
  companies: readonly Company[];
  userMenu: ReactNode;
  children: ReactNode;
}) {
  const router = useRouter();
  const switchCompany = useSwitchActiveCompany();
  const leaveCompany = useLeaveActiveCompany();
  const companyQuery = useQuery({ ...companyQueryOptions(active.id), placeholderData: active });
  const company = companyQuery.data ?? active;
  const lost =
    isApiError(companyQuery.error) &&
    (companyQuery.error.status === 403 || companyQuery.error.status === 404);

  useEffect(() => {
    if (lost) leaveCompany(active.id);
  }, [lost, leaveCompany, active.id]);

  const value = useMemo<ActiveCompany>(
    () => ({ company, membership: company.membership ?? NO_MEMBERSHIP }),
    [company],
  );

  return (
    <ActiveCompanyProvider value={value}>
      <AppShell
        kind={company.kind}
        membership={value.membership}
        companySwitcher={
          <CompanySwitcher
            companies={companies}
            active={company}
            onChoose={(chosen) => {
              switchCompany(chosen.id);
              router.push(HOME_PATH);
            }}
          />
        }
        userMenu={userMenu}
      >
        {children}
      </AppShell>
    </ActiveCompanyProvider>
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

  const list = companies.data;
  const active = list && storedId ? (list.find((company) => company.id === storedId) ?? null) : null;
  const staleStoredId = Boolean(list && storedId && !active);
  const isPicker = pathname === PICKER_PATH;
  const allowsBare =
    isPicker || (BARE_WHEN_NO_COMPANY as readonly string[]).includes(pathname);
  const needsPicker = Boolean(list) && !active && !allowsBare;

  useEffect(() => {
    if (staleStoredId) clearActiveCompanyId();
  }, [staleStoredId]);

  useEffect(() => {
    if (needsPicker) router.replace(pickerHref(window.location));
  }, [needsPicker, router]);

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
    <UserMenu name={me.data.name} email={me.data.email} onSignOut={() => logout.mutate()} />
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
      <ActiveFrame active={active} companies={list} userMenu={userMenu}>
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
