import { vi } from "vitest";

export const router = {
  push: vi.fn(),
  replace: vi.fn(),
  back: vi.fn(),
  forward: vi.fn(),
  refresh: vi.fn(),
  prefetch: vi.fn(),
};

export const location = {
  pathname: "/",
  search: new URLSearchParams(),
};

export function setLocation(pathname: string, search = ""): void {
  location.pathname = pathname;
  location.search = new URLSearchParams(search);
}

export function resetNavigation(): void {
  setLocation("/");
  for (const method of Object.values(router)) method.mockReset();
}

export const nextNavigationMock = {
  useRouter: () => router,
  usePathname: () => location.pathname,
  useSearchParams: () => location.search,
};
