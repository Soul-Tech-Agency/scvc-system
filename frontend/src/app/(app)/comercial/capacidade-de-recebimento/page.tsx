import type { Metadata } from "next";

import { ReceivingCapacityPage } from "@/features/finance/components/receiving-capacity-page";

export const metadata: Metadata = { title: "Capacidade de recebimento" };

export default function ReceivingCapacityRoute() {
  return <ReceivingCapacityPage />;
}
