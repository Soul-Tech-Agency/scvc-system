import { renderHook } from "@testing-library/react";
import { beforeEach, expect, it, vi } from "vitest";

import { resetNavigation, router } from "@/test/navigation";

import { useFormRouter } from "./use-form-router";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

beforeEach(resetNavigation);

it("goes to another page only while the form is on the screen", () => {
  const { result, unmount } = renderHook(() => useFormRouter());

  result.current.push("/parceiros/p1");
  unmount();
  result.current.push("/parceiros/p2");

  expect(router.push.mock.calls).toEqual([["/parceiros/p1"]]);
});
