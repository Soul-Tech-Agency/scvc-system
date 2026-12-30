import type { Metadata } from "next";

import { FreshPage } from "@/components/shared/fresh-page";
import { MonthSalariesPage } from "@/features/finance/components/month-salaries-page";

export const metadata: Metadata = { title: "Salários do mês" };

export default function MonthSalariesRoute() {
  return (
    <FreshPage>
      <MonthSalariesPage />
    </FreshPage>
  );
}
