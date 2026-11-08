import type { Metadata } from "next";

import { FreshPage } from "@/components/shared/fresh-page";
import { MemberAddPage } from "@/features/party/components/member-form";

export const metadata: Metadata = { title: "Adicionar membro" };

export default function MemberAddRoute() {
  return (
    <FreshPage>
      <MemberAddPage />
    </FreshPage>
  );
}
