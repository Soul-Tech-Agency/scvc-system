"use client";

import { Building2, Plus } from "lucide-react";
import Link from "next/link";
import { useRouter } from "next/navigation";
import { useEffect } from "react";

import { CompanyList, CompanyListSkeleton } from "@/components/shared/company-list";
import {
  COMPANIES_ERROR,
  NO_COMPANY_DESCRIPTION,
  NO_COMPANY_TITLE,
  PICKER_TITLE,
} from "@/components/shared/company-picker-dialog";
import { REMOVED_COMPANIES_LABEL } from "@/components/shared/company-switcher";
import { EmptyState } from "@/components/shared/empty-state";
import { ErrorAlert } from "@/components/shared/error-state";
import { PageHeader } from "@/components/shared/page-header";
import { EXPORTS_LABEL } from "@/components/shared/user-menu";
import { Button } from "@/components/ui/button";
import { useSwitchActiveCompany } from "@/lib/account/company-choice";
import {
  useCompanies,
  useHasActiveExports,
  useHasRemovedCompanies,
  type Company,
} from "@/lib/account/queries";
import { useActiveCompanyId } from "@/lib/active-company";
import { errorMessage } from "@/lib/api/api-error";
import { safeReturnPath, withReturnPath } from "@/lib/return-path";
import {
  COMPANY_EXPORTS_PATH,
  CREATE_COMPANY_PATH,
  HOME_PATH,
  REMOVED_COMPANIES_PATH,
} from "@/lib/routes";
import { useSearchParam } from "@/lib/use-search-param";

const LINK_CLASSES = "h-auto min-h-11 px-0 md:min-h-6";

function AfterCompanyLinks() {
  const showRemoved = useHasRemovedCompanies();
  const showExports = useHasActiveExports();
  if (!showRemoved && !showExports) return null;
  return (
    <div className="flex flex-col items-start gap-1">
      {showRemoved ? (
        <Button asChild variant="link" className={LINK_CLASSES}>
          <Link href={REMOVED_COMPANIES_PATH}>{REMOVED_COMPANIES_LABEL}</Link>
        </Button>
      ) : null}
      {showExports ? (
        <Button asChild variant="link" className={LINK_CLASSES}>
          <Link href={COMPANY_EXPORTS_PATH}>{EXPORTS_LABEL}</Link>
        </Button>
      ) : null}
    </div>
  );
}

export function CompanyPickerPage({ returnPath }: { returnPath: string | null }) {
  const router = useRouter();
  const companies = useCompanies();
  const storedId = useActiveCompanyId();
  const switchCompany = useSwitchActiveCompany();
  const list = companies.data;
  const destination = returnPath ?? HOME_PATH;
  const createHref = withReturnPath(CREATE_COMPANY_PATH, returnPath);
  const onlyChoice = list?.length === 1 && storedId === null ? list[0] : null;

  useEffect(() => {
    if (!onlyChoice) return;
    switchCompany(onlyChoice.id);
    router.replace(destination);
  }, [onlyChoice, switchCompany, router, destination]);

  const choose = (company: Company) => {
    switchCompany(company.id);
    router.push(destination);
  };

  let content;
  if (companies.isPending || onlyChoice) {
    content = <CompanyListSkeleton />;
  } else if (!list) {
    content = (
      <ErrorAlert
        message={`${COMPANIES_ERROR} ${errorMessage(companies.error)}`}
        onRetry={() => void companies.refetch()}
      />
    );
  } else if (list.length === 0) {
    content = (
      <div className="flex flex-col gap-4">
        <div className="rounded-lg border">
          <EmptyState
            icon={Building2}
            title={NO_COMPANY_TITLE}
            description={NO_COMPANY_DESCRIPTION}
            action={
              <Button asChild>
                <Link href={createHref}>Criar companhia</Link>
              </Button>
            }
          />
        </div>
        <AfterCompanyLinks />
      </div>
    );
  } else {
    content = (
      <div className="flex flex-col gap-4">
        <CompanyList companies={list} onChoose={choose} focusFirst />
        <Button asChild variant="outline" className="self-start max-sm:w-full">
          <Link href={createHref}>
            <Plus aria-hidden="true" />
            Criar outra companhia
          </Link>
        </Button>
        <AfterCompanyLinks />
      </div>
    );
  }

  return (
    <div className="mx-auto w-full max-w-2xl">
      <PageHeader
        title={PICKER_TITLE}
        description="Você pode trocar de companhia a qualquer momento, pelo menu no topo."
      />
      {content}
    </div>
  );
}

export function CompanyPickerFromUrl() {
  return <CompanyPickerPage returnPath={safeReturnPath(useSearchParam("retorno"))} />;
}
