import type { Metadata } from "next";

import { FreshPage } from "@/components/shared/fresh-page";
import { MemberEditPage } from "@/features/party/components/member-form";

export const metadata: Metadata = { title: "Membros" };

export default async function MemberEditRoute({ params }: { params: Promise<{ id: string }> }) {
  const { id } = await params;
  return (
    <FreshPage>
      <MemberEditPage id={id} />
    </FreshPage>
  );
}
