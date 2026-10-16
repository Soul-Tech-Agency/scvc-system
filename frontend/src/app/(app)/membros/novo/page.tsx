import type { Metadata } from "next";

import { MemberAddPage } from "@/features/party/components/member-form";

export const metadata: Metadata = { title: "Adicionar membro" };

export default function MemberAddRoute() {
  return <MemberAddPage />;
}
