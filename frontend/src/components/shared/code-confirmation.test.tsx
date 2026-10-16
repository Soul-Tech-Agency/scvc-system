import { act, render, renderHook, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useForm } from "react-hook-form";
import { afterEach, describe, expect, it, vi } from "vitest";

import { ApiError, networkError } from "@/lib/api/api-error";
import { apiErrorTarget } from "@/lib/form-errors";

import {
  CODE_MESSAGES,
  CODE_STEP_ALERTS,
  CodeField,
  ResendCode,
  formatWait,
} from "./code-confirmation";

function Field({ wrongAttempts = 0, resent = false, onComplete = vi.fn(), error }: {
  wrongAttempts?: number;
  resent?: boolean;
  onComplete?: (code: string) => void;
  error?: string;
}) {
  const form = useForm<{ code: string }>({ defaultValues: { code: "" } });
  if (error && !form.formState.errors.code) form.setError("code", { type: "invalid_code", message: error });
  return (
    <CodeField
      control={form.control}
      name="code"
      verb="entramos"
      onComplete={onComplete}
      wrongAttempts={wrongAttempts}
      resent={resent}
    />
  );
}

describe("CodeField", () => {
  it("labels the slots and announces the automatic submit", () => {
    render(<Field />);
    const input = screen.getByRole("textbox", { name: "Código de 6 dígitos" });

    expect(input).toHaveAccessibleDescription("Ao digitar o último número, entramos sozinhos.");
    expect(input).toHaveAttribute("autocomplete", "one-time-code");
    expect(input).toHaveFocus();
  });

  it("calls onComplete with the sixth digit", async () => {
    const onComplete = vi.fn();
    render(<Field onComplete={onComplete} />);

    await userEvent.type(screen.getByRole("textbox", { name: "Código de 6 dígitos" }), "012345");

    expect(onComplete).toHaveBeenCalledWith("012345");
  });

  it("adds the five-errors line after the third wrong attempt", () => {
    render(<Field wrongAttempts={3} error={CODE_MESSAGES.wrong} />);

    expect(screen.getByRole("textbox", { name: "Código de 6 dígitos" })).toHaveAccessibleDescription(
      `${CODE_MESSAGES.wrong} ${CODE_MESSAGES.manyWrong}`,
    );
  });

  it("does not add it before the third", () => {
    render(<Field wrongAttempts={2} error={CODE_MESSAGES.wrong} />);

    expect(screen.queryByText(CODE_MESSAGES.manyWrong)).not.toBeInTheDocument();
  });

  it("shows the hourly limit after a resend", () => {
    render(<Field resent />);

    expect(screen.getByText(CODE_MESSAGES.hourlyLimit)).toBeInTheDocument();
  });
});

describe("ResendCode", () => {
  afterEach(() => {
    vi.useRealTimers();
  });

  it("formats the wait", () => {
    expect(formatWait(60)).toBe("1:00");
    expect(formatWait(45)).toBe("0:45");
    expect(formatWait(5)).toBe("0:05");
  });

  it("offers the link when no code is known to have been asked", () => {
    const onResend = vi.fn();
    render(<ResendCode availableAt={null} onResend={onResend} pending={false} />);

    expect(screen.getByRole("button", { name: "Pedir novo código" })).toBeEnabled();
    expect(screen.getByRole("status")).toHaveTextContent("");
  });

  it("counts down as plain text, then offers the link and says so", async () => {
    vi.useFakeTimers({ now: new Date("2026-10-15T12:00:00Z") });
    const onResend = vi.fn();
    render(
      <ResendCode availableAt={Date.now() + 45_000} onResend={onResend} pending={false} />,
    );
    await act(() => vi.advanceTimersByTimeAsync(10));

    expect(screen.queryByRole("button", { name: "Pedir novo código" })).not.toBeInTheDocument();
    expect(screen.getByText("Pedir novo código em 0:45")).toHaveAttribute("aria-hidden", "true");
    expect(screen.getByText("Pedir novo código em 0:50")).toHaveClass("sr-only");

    await act(() => vi.advanceTimersByTimeAsync(46_000));

    expect(screen.getByRole("button", { name: "Pedir novo código" })).toBeInTheDocument();
    expect(screen.getByRole("status")).toHaveTextContent("Você já pode pedir um novo código.");
  });

  it("keeps the focus where the link was after asking", async () => {
    function Host() {
      return <ResendCode availableAt={null} onResend={() => undefined} pending={false} />;
    }
    const { rerender } = render(<Host />);
    await userEvent.click(screen.getByRole("button", { name: "Pedir novo código" }));

    rerender(<ResendCode availableAt={Date.now() + 60_000} onResend={() => undefined} pending={false} />);

    expect(document.activeElement).toHaveTextContent("Pedir novo código em");
  });
});

describe("CODE_STEP_ALERTS", () => {
  const codes = { invalid_code: "code" as const, ...CODE_STEP_ALERTS };
  const codeForm = () =>
    renderHook(() => useForm<{ code: string }>({ defaultValues: { code: "" } })).result.current;

  it("keeps too many attempts in the step's alert, as a 422 now and a 429 later", () => {
    const form = codeForm();
    for (const status of [422, 429]) {
      const error = new ApiError({
        status,
        code: "too_many_attempts",
        message: "Muitas tentativas. Tente de novo mais tarde.",
      });
      expect(apiErrorTarget(form, error, { codes })).toBe("alert");
    }
  });

  it("keeps the rate limit and a network failure in the alert, and a wrong code on the field", () => {
    const form = codeForm();
    expect(
      apiErrorTarget(form, new ApiError({ status: 429, code: "too_many_requests", message: "x" }), { codes }),
    ).toBe("alert");
    expect(apiErrorTarget(form, networkError(), { codes })).toBe("alert");
    expect(
      apiErrorTarget(form, new ApiError({ status: 422, code: "invalid_code", message: "x" }), { codes }),
    ).toBe("code");
  });
});
