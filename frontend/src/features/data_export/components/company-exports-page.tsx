import { Info } from "lucide-react";
import { Suspense } from "react";

import { LoadingState } from "@/components/shared/loading-state";
import { PageBreadcrumb } from "@/components/shared/page-breadcrumb";
import { PageHeader } from "@/components/shared/page-header";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { PICKER_PATH } from "@/lib/routes";

import { COMPANY_EXPORTS_TEXTS } from "./company-export-texts";
import { CompanyExportsList } from "./company-exports-list";

export function CompanyExportsPage() {
  return (
    <div className="mx-auto w-full max-w-4xl">
      <PageHeader
        title={COMPANY_EXPORTS_TEXTS.title}
        description={COMPANY_EXPORTS_TEXTS.description}
        breadcrumb={
          <PageBreadcrumb
            trail={[{ label: COMPANY_EXPORTS_TEXTS.crumb, href: PICKER_PATH }]}
            current={COMPANY_EXPORTS_TEXTS.title}
          />
        }
      />
      <Alert variant="info" role="status" className="mb-6">
        <Info aria-hidden="true" />
        <AlertDescription>
          <p>{COMPANY_EXPORTS_TEXTS.xmlNotice}</p>
        </AlertDescription>
      </Alert>
      <Suspense fallback={<LoadingState rows={3} mobileRows={3} />}>
        <CompanyExportsList />
      </Suspense>
    </div>
  );
}
