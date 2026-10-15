import type { components } from "@/lib/api/schema";

type UserData = components["schemas"]["UserData"];
type CompanyData = components["schemas"]["CompanyData"];
type SessionData = components["schemas"]["SessionData"];

export function aUser(overrides: Partial<UserData> = {}): UserData {
  return {
    id: "01960000-0000-7000-8000-000000000001",
    name: "Luan Vinicius Dias",
    email: "luan@fazenda.com.br",
    phone: "+5514999991111",
    document: "52998224725",
    confirmed_at: "2026-10-10T11:00:00Z",
    created_at: "2026-10-10T10:58:00Z",
    deleted_at: null,
    ...overrides,
  };
}

export function aCompany(overrides: Partial<CompanyData> = {}): CompanyData {
  return {
    id: "01960000-0000-7000-8000-0000000000c1",
    name: "Cerealista Boa Safra",
    document: "11222333000181",
    kind: "grain_merchant",
    membership: {
      member_id: "01960000-0000-7000-8000-0000000000a1",
      role: "owner",
      permissions: [],
    },
    created_at: "2026-10-10T11:00:00Z",
    deleted_at: null,
    ...overrides,
  };
}

export function aSession(overrides: Partial<SessionData> = {}): SessionData {
  return {
    id: "01960000-0000-7000-8000-0000000000e1",
    current: true,
    ip: "177.12.0.1",
    user_agent:
      "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/141.0 Safari/537.36",
    created_at: "2026-10-10T11:12:00Z",
    expires_at: "2026-11-09T11:12:00Z",
    ended_at: null,
    ...overrides,
  };
}

export function pageOf<T>(data: T[], perPage = 100) {
  return { data, meta: { page: 1, per_page: perPage, total: data.length } };
}

export function errorBody(code: string, message: string, field?: string) {
  return { error: { code, message, field: field ?? null } };
}
