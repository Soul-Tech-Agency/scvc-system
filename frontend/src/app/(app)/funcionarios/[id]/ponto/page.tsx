import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { EmployeeTimeSheetPage } from "@/features/staff/components/employee-time-sheet-page";

export const metadata: Metadata = { title: "Ponto" };

export default async function EmployeeTimeSheetRoute({ params }: { params: Promise<{ id: string }> }) {
  const { id } = await params;
  return (
    <FreshPage>
      <Suspense>
        <EmployeeTimeSheetPage id={id} />
      </Suspense>
    </FreshPage>
  );
}
