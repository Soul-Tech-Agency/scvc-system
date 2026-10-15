import type { Metadata } from "next";

import { ProfilePage } from "@/features/party/components/profile-page";

export const metadata: Metadata = { title: "Meu perfil" };

export default function ProfileRoute() {
  return <ProfilePage />;
}
