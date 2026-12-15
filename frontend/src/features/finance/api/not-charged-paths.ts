import type { TitleDetail } from "./titles";

type Json<T> = { content: { "application/json": T } };

type ApiErrorBody = { error: { code: string; message: string; field?: string | null } };
type Failures = Record<400 | 401 | 403 | 404 | 409 | 422 | 500, Json<ApiErrorBody>>;

type Op<B, R> = {
  parameters: { query?: never; header?: never; path: { id: string }; cookie?: never };
  requestBody: Json<B>;
  responses: R & Failures;
};

export type NotChargedBody = {
  amount: number;
  settled_on: string;
  reason: string;
  version: number;
};

export type RegisterNotChargedBody = NotChargedBody & { preview_token: string };

export type ReverseOffsetBody = { reason: string; version: number };

export type NotChargedPreviewTitle = {
  id: string;
  kind: string;
  origin: string;
  description: string;
  partner_name: string | null;
  issued_on: string;
  amount: number;
  open_amount: number;
};

export type NotChargedInstallment = {
  number: number;
  due_on: string;
  open_amount: number;
  closes: number;
};

export type NotChargedCommission = {
  present: boolean;
  commissions: unknown[];
  payable: unknown;
  broker_debit_proposed: number | null;
};

export type NotChargedPreview = {
  title: NotChargedPreviewTitle;
  purpose: string;
  amount: number;
  open_after: number;
  installments: NotChargedInstallment[];
  settled_on: string;
  reason: string;
  commission: NotChargedCommission;
  preview_token: string | null;
};

export interface NotChargedPaths {
  "/titles/{id}/not-charged/preview": {
    post: Op<NotChargedBody, { 200: Json<{ data: NotChargedPreview }> }>;
  };
  "/titles/{id}/not-charged": {
    post: Op<RegisterNotChargedBody, { 201: Json<{ data: TitleDetail }> }>;
  };
  "/offsets/{id}/reverse": {
    post: Op<ReverseOffsetBody, { 200: Json<{ data: TitleDetail }> }>;
  };
}
