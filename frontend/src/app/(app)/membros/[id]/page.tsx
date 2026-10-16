import type { Metadata } from "next";

import { MemberEditPage } from "@/features/party/components/member-form";

export const metadata: Metadata = { title: "Membros" };

export default async function MemberEditRoute({ params }: { params: Promise<{ id: string }> }) {
  const { id } = await params;
  return <MemberEditPage id={id} />;
}
