import { renderHook } from "@testing-library/react";
import { useForm } from "react-hook-form";
import { describe, expect, it, vi } from "vitest";

import { ApiError } from "@/lib/api/api-error";
import { notify } from "@/lib/notify";

import { applyApiError, FORM_ALERT_ERROR } from "./form-errors";

type Values = { name: string; address: { zip: string } };

function fakeForm() {
  const { result } = renderHook(() =>
    useForm<Values>({ defaultValues: { name: "", address: { zip: "" } } }),
  );
  const form = result.current;
  vi.spyOn(form, "setError");
  return form;
}

const invalid = (field: string | null) =>
  new ApiError({ status: 422, code: "invalid", message: "Informe o nome.", field });

describe("applyApiError", () => {
  it("puts a 422 invalid on its field and focuses it", () => {
    const form = fakeForm();

    expect(applyApiError<Values>(form, invalid("name"))).toBe("name");
    expect(form.setError).toHaveBeenCalledWith(
      "name",
      { type: "invalid", message: "Informe o nome." },
      { shouldFocus: true },
    );
  });

  it("finds nested fields and mapped API names", () => {
    const form = fakeForm();

    expect(applyApiError<Values>(form, invalid("address.zip"))).toBe("address.zip");
    expect(
      applyApiError<Values>(form, invalid("zip_code"), {
        fields: { zip_code: "address.zip" },
      }),
    ).toBe("address.zip");
  });

  it("puts a 422 invalid for a field not in the form in the form's alert", () => {
    const form = fakeForm();

    expect(applyApiError<Values>(form, invalid("unknown"))).toBe("alert");
    expect(form.setError).toHaveBeenCalledWith(FORM_ALERT_ERROR, {
      type: "invalid",
      message: "Informe o nome.",
    });
  });

  it("shows any other error's message in a toast", () => {
    const toast = vi.spyOn(notify, "error").mockImplementation(() => 1);
    const form = fakeForm();
    const conflict = new ApiError({
      status: 409,
      code: "conflict",
      message: "Já existe um parceiro com este documento.",
    });

    expect(applyApiError<Values>(form, conflict)).toBe("toast");
    expect(toast).toHaveBeenCalledWith("Já existe um parceiro com este documento.");
    expect(form.setError).not.toHaveBeenCalled();
  });

  it("routes a specific code where the screen says", () => {
    const form = fakeForm();
    const taken = new ApiError({
      status: 409,
      code: "document_taken",
      message: "Este documento já está cadastrado.",
    });

    expect(applyApiError<Values>(form, taken, { codes: { document_taken: "name" } })).toBe(
      "name",
    );
  });

  it("shows the internal error text for an error that is not from the API", () => {
    const toast = vi.spyOn(notify, "error").mockImplementation(() => 1);

    expect(applyApiError<Values>(fakeForm(), new TypeError("boom"))).toBe("toast");
    expect(toast).toHaveBeenCalledWith("Erro interno. Tente novamente.");
  });

  it("leaves a 401 to the session handling", () => {
    const toast = vi.spyOn(notify, "error").mockImplementation(() => 1);
    const form = fakeForm();
    const ended = new ApiError({ status: 401, code: "unauthenticated", message: "x" });

    expect(applyApiError<Values>(form, ended)).toBe("none");
    expect(toast).not.toHaveBeenCalled();
    expect(form.setError).not.toHaveBeenCalled();
  });
});

describe("applyApiError, errors the shell handles and a fallback", () => {
  it("leaves company_required to the company picker", () => {
    const form = fakeForm();
    const error = vi.spyOn(notify, "error");

    const target = applyApiError<Values>(
      form,
      new ApiError({ status: 400, code: "company_required", message: "Escolha a companhia." }),
    );

    expect(target).toBe("none");
    expect(error).not.toHaveBeenCalled();
    expect(form.setError).not.toHaveBeenCalled();
  });

  it("sends errors the screen does not name to its fallback", () => {
    const form = fakeForm();

    const target = applyApiError<Values>(
      form,
      new ApiError({ status: 500, code: "internal", message: "Erro interno. Tente novamente." }),
      { fallback: "alert" },
    );

    expect(target).toBe("alert");
    expect(form.setError).toHaveBeenCalledWith(FORM_ALERT_ERROR, {
      type: "internal",
      message: "Erro interno. Tente novamente.",
    });
  });
});
