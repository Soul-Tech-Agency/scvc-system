import { render, renderHook, screen } from "@testing-library/react";
import type { ReactNode } from "react";
import { describe, expect, it } from "vitest";

import {
  ActiveCompanyProvider,
  useCan,
  useCanAll,
  useCanAny,
  type ActiveCompany,
} from "@/lib/account/active-company-context";
import { aCompany } from "@/test/factories";

import { RequirePermission } from "./require-permission";

function as(membership: ActiveCompany["membership"]) {
  return function Wrapper({ children }: { children: ReactNode }) {
    return (
      <ActiveCompanyProvider value={{ company: aCompany(), membership }}>
        {children}
      </ActiveCompanyProvider>
    );
  };
}

const owner = as({ member_id: "m1", role: "owner", permissions: [] });
const clerk = as({ member_id: "m2", role: "restricted", permissions: ["partner:read"] });

describe("RequirePermission", () => {
  it("shows its content to an owner", () => {
    render(
      <RequirePermission permission="partner:create">
        <button type="button">Cadastrar parceiro</button>
      </RequirePermission>,
      { wrapper: owner },
    );

    expect(screen.getByRole("button", { name: "Cadastrar parceiro" })).toBeInTheDocument();
  });

  it("hides its content from a member without the permission, showing the fallback", () => {
    render(
      <RequirePermission permission="partner:create" fallback={<p>Somente leitura</p>}>
        <button type="button">Cadastrar parceiro</button>
      </RequirePermission>,
      { wrapper: clerk },
    );

    expect(screen.queryByRole("button")).toBeNull();
    expect(screen.getByText("Somente leitura")).toBeInTheDocument();
  });

  it("shows its content when the member holds any of a list", () => {
    render(
      <RequirePermission permission={["movement:create", "partner:read"]}>
        <p>Visível</p>
      </RequirePermission>,
      { wrapper: clerk },
    );

    expect(screen.getByText("Visível")).toBeInTheDocument();
  });

  it("keeps owner-only content from a restricted member", () => {
    render(
      <RequirePermission permission="owner">
        <p>Perfil fiscal</p>
      </RequirePermission>,
      { wrapper: clerk },
    );

    expect(screen.queryByText("Perfil fiscal")).toBeNull();
  });

  it("shows nothing without an active company", () => {
    render(
      <RequirePermission permission="partner:read">
        <p>Parceiros</p>
      </RequirePermission>,
    );

    expect(screen.queryByText("Parceiros")).toBeNull();
  });
});

describe("useCan, useCanAny and useCanAll", () => {
  it("answer by the active company's membership", () => {
    expect(renderHook(() => useCan("partner:read"), { wrapper: clerk }).result.current).toBe(true);
    expect(renderHook(() => useCan("partner:delete"), { wrapper: clerk }).result.current).toBe(false);
    expect(
      renderHook(() => useCanAny(["partner:delete", "partner:read"]), { wrapper: clerk }).result
        .current,
    ).toBe(true);
    expect(renderHook(() => useCanAny([]), { wrapper: owner }).result.current).toBe(false);
    expect(renderHook(() => useCanAll(["partner:read"]), { wrapper: clerk }).result.current).toBe(true);
    expect(
      renderHook(() => useCanAll(["partner:read", "partner:delete"]), { wrapper: clerk }).result.current,
    ).toBe(false);
    expect(renderHook(() => useCanAll(["partner:delete"]), { wrapper: owner }).result.current).toBe(true);
  });
});
