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
import { EmptyState } from "@/components/shared/empty-state";
import { ErrorAlert } from "@/components/shared/error-state";
import { PageHeader } from "@/components/shared/page-header";
import { Button } from "@/components/ui/button";
import { useSwitchActiveCompany } from "@/lib/account/company-choice";
import { useCompanies, type Company } from "@/lib/account/queries";
import { useActiveCompanyId } from "@/lib/active-company";
import { errorMessage } from "@/lib/api/api-error";
import { safeReturnPath, withReturnPath } from "@/lib/return-path";
import { CREATE_COMPANY_PATH, HOME_PATH } from "@/lib/routes";
import { useSearchParam } from "@/lib/use-search-param";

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
