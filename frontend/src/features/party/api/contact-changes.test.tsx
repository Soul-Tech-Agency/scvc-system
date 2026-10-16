import { QueryClientProvider } from "@tanstack/react-query";
import { act, renderHook } from "@testing-library/react";
import type { ReactNode } from "react";
import { describe, expect, it } from "vitest";

import { accountKeys } from "@/lib/account/keys";
import { aUser, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { createTestQueryClient } from "@/test/render";

import {
  contactOf,
  hasContact,
  useConfirmContactChange,
  useRequestContactChange,
} from "./contact-changes";

function setup() {
  const queryClient = createTestQueryClient();
  function wrapper({ children }: { children: ReactNode }) {
    return <QueryClientProvider client={queryClient}>{children}</QueryClientProvider>;
  }
  return { queryClient, wrapper };
}

describe("contact change api", () => {
  it("asks for a new e-mail with only the e-mail, and a new phone with only the phone", async () => {
    const sent: unknown[] = [];
    server.use(
      http.post("/me/contact-changes", async ({ request, response }) => {
        const body = await request.json();
        sent.push(body);
        return response(202).json({
          data: {
            id: "cc1",
            channel: "email" in body ? "email" : "whatsapp",
            destination: "email" in body ? body.email : "+5514977776666",
            created_at: "2026-10-15T10:00:00Z",
          },
        });
      }),
    );
    const { wrapper } = setup();
    const { result } = renderHook(() => useRequestContactChange(), { wrapper });

    const email = await act(() =>
      result.current.mutateAsync({ channel: "email", contact: "nova@fazenda.com.br" }),
    );
    const phone = await act(() =>
      result.current.mutateAsync({ channel: "phone", contact: "+5514977776666" }),
    );

    expect(sent).toEqual([{ email: "nova@fazenda.com.br" }, { phone: "+5514977776666" }]);
    expect(email.destination).toBe("nova@fazenda.com.br");
    expect(phone.channel).toBe("whatsapp");
  });

  it("confirms the code with the new contact and marks the account's data as stale", async () => {
    let sent: unknown = null;
    server.use(
      http.post("/auth/contact-changes", async ({ request, response }) => {
        sent = await request.json();
        return response(200).json({ data: { channel: "whatsapp", destination: "+5514977776666" } });
      }),
    );
    const { queryClient, wrapper } = setup();
    queryClient.setQueryData(accountKeys.me(), aUser());
    const { result } = renderHook(() => useConfirmContactChange(), { wrapper });

    const confirmed = await act(() =>
      result.current.mutateAsync({ channel: "phone", contact: "+5514977776666", code: "012345" }),
    );

    expect(sent).toEqual({ phone: "+5514977776666", code: "012345" });
    expect(confirmed.destination).toBe("+5514977776666");
    expect(queryClient.getQueryState(accountKeys.me())?.isInvalidated).toBe(true);
  });

  it("tells whether the profile already shows the new contact", async () => {
    let user = aUser();
    server.use(http.get("/me", ({ response }) => response(200).json({ data: user })));
    const { queryClient } = setup();

    await expect(hasContact(queryClient, "email", "nova@fazenda.com.br")).resolves.toBe(false);
    user = aUser({ email: "nova@fazenda.com.br" });
    await expect(hasContact(queryClient, "email", "nova@fazenda.com.br")).resolves.toBe(true);
    expect(contactOf(user, "phone")).toBe("+5514999991111");
  });

  it("answers no when the profile cannot be read", async () => {
    server.use(
      http.get("/me", ({ response }) => response(500).json(errorBody("internal", "Erro interno."))),
    );
    const { queryClient } = setup();

    await expect(hasContact(queryClient, "phone", "+5514977776666")).resolves.toBe(false);
  });
});
