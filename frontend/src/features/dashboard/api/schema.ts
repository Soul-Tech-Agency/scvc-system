export interface paths {
    "/dashboard": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get: operations["dashboard_get"];
        put: operations["dashboard_put"];
        post?: never;
        delete: operations["dashboard_reset"];
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/dashboard/suggestions": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        post: operations["dashboard_suggest"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/dashboard/catalog": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get: operations["dashboard_catalog"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/dashboard/values": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get: operations["dashboard_values"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/dashboard/preview": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        post: operations["dashboard_preview"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
}
export type webhooks = Record<string, never>;
export interface components {
    schemas: {
        Unit: "brl" | "kg" | "sc" | "t" | "product_unit" | "count" | "brl_per_sc" | "brl_per_kg" | "brl_per_t" | "none";
        Formula: {
            metric: string;
            params?: {
                account_id?: string;
                due_until?: string;
                owner?: "company" | "third_parties";
                product_id?: string;
                harvest?: string;
                season?: "first" | "second" | "third" | "none";
                unit?: "kg" | "sc" | "t";
            };
        } | {
            const: string;
        } | {
            op: "add" | "mul";
            args: components["schemas"]["Formula"][];
        } | {
            op: "sub" | "div";
            args: components["schemas"]["Formula"][];
        };
        Card: {
            id: string;
            kind: "number";
            title: string;
            width: 1 | 2 | 3;
            format: "auto" | "number" | "percent" | "integer";
            formula: components["schemas"]["Formula"];
        };
        DashboardInput: {
            version: number;
            cards: components["schemas"]["Card"][];
        };
        DashboardData: {
            data: {
                version: number;
                cards: components["schemas"]["Card"][];
            };
        };
        CatalogData: {
            data: {
                metrics: {
                    id: string;
                    name: string;
                    unit: "brl" | "quantity" | "count" | "brl_per_sc" | "brl_or_quantity";
                    params: ("account_id" | "due_until" | "product_id" | "harvest" | "season" | "owner" | "unit")[];
                }[];
                accounts: {
                    id: string;
                    name: string;
                }[];
                products: {
                    id: string;
                    name: string;
                    grain: boolean;
                    crop: string | null;
                    unit_label: string;
                }[];
                harvests: {
                    id: string;
                    name: string;
                    crop: string;
                    season: "first" | "second" | "third" | null;
                    starts_on: string;
                    ends_on: string;
                    current: boolean;
                }[];
            };
        };
        CardValue: {
            id: string;
            state: "ok" | "no_permission" | "unavailable" | "division_by_zero" | "too_large" | "no_current_harvest" | "failed";
            value: string | null;
            reason?: {
                code: "not_found" | "no_board_price" | "no_priced_purchase" | "no_priced_sale" | "not_served" | "source_failed" | "deadline";
                product_id?: string;
            } | null;
            unit: components["schemas"]["Unit"] | null;
            warnings: {
                code: "mixed_units";
                units: components["schemas"]["Unit"][];
            }[];
            harvests: components["schemas"]["HarvestRef"][];
            lines: {
                harvest: components["schemas"]["HarvestRef"];
                value: string;
                unit: components["schemas"]["Unit"];
            }[] | null;
        };
        HarvestRef: {
            id: string;
            name: string;
            crop: string;
        };
        ValuesData: {
            data: {
                version: number;
                evaluated_at: string;
                cards: components["schemas"]["CardValue"][];
            };
        };
        ErrorBody: {
            error: {
                code: string;
                message: string;
                field?: string;
            };
        };
    };
    responses: {
        Error: {
            headers: {
                [name: string]: unknown;
            };
            content: {
                "application/json": components["schemas"]["ErrorBody"];
            };
        };
    };
    parameters: {
        XCompanyId: string;
    };
    requestBodies: never;
    headers: never;
    pathItems: never;
}
export type $defs = Record<string, never>;
export interface operations {
    dashboard_get: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["DashboardData"];
                };
            };
            403: components["responses"]["Error"];
        };
    };
    dashboard_put: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["DashboardInput"];
            };
        };
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["DashboardData"];
                };
            };
            409: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["ErrorBody"];
                };
            };
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["ErrorBody"];
                };
            };
        };
    };
    dashboard_reset: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": {
                    version: number;
                };
            };
        };
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["DashboardData"];
                };
            };
            409: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["ErrorBody"];
                };
            };
        };
    };
    dashboard_suggest: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": {
                    version: number;
                };
            };
        };
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": {
                        data: components["schemas"]["DashboardData"]["data"];
                        meta: {
                            truncated: boolean;
                        };
                    };
                };
            };
            409: components["responses"]["Error"];
        };
    };
    dashboard_catalog: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["CatalogData"];
                };
            };
        };
    };
    dashboard_values: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["ValuesData"];
                };
            };
            503: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["ErrorBody"];
                };
            };
        };
    };
    dashboard_preview: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": {
                    card?: components["schemas"]["Card"];
                    card_id?: string;
                } & (unknown | unknown);
            };
        };
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": {
                        data: components["schemas"]["CardValue"];
                    };
                };
            };
            404: components["responses"]["Error"];
            422: components["responses"]["Error"];
            503: components["responses"]["Error"];
        };
    };
}
