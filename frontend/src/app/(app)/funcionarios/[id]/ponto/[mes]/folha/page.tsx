import type { Metadata } from "next";

import { FreshPage } from "@/components/shared/fresh-page";
import { TimeSheetPrintPage } from "@/features/staff/components/time-sheet-print-page";

export const metadata: Metadata = { title: "Folha de ponto" };

export default async function TimeSheetPrintRoute({ params }: { params: Promise<{ id: string; mes: string }> }) {
  const { id, mes } = await params;
  return (
    <FreshPage>
      <TimeSheetPrintPage id={id} month={mes} />
    </FreshPage>
  );
}
