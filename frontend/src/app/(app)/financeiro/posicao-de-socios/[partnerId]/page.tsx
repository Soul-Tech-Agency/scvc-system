import { redirect } from "next/navigation";

export default async function ShareholderPositionRoute({
  params,
}: PageProps<"/financeiro/posicao-de-socios/[partnerId]">) {
  const { partnerId } = await params;
  redirect(`/parceiros/${partnerId}/posicao`);
}
