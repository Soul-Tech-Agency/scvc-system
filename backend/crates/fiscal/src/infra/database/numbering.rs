macro_rules! live_voidings {
    ($company:literal, $environment:literal, $series:literal) => {
        concat!(
            "FROM fiscal.number_voidings v WHERE v.company_id = ",
            $company,
            " AND v.environment = ",
            $environment,
            " AND v.series = ",
            $series,
            " AND v.status <> 'rejected'"
        )
    };
}

/// The first number from the counter on that no live voiding holds: what every reader of a
/// counter takes as the next number.
macro_rules! next_free_number {
    ($counter:literal, $environment:literal) => {
        concat!(
            "(SELECT min(n.number) FROM (
                SELECT ",
            $counter,
            " AS number UNION ALL SELECT v.last_number + 1 ",
            live_voidings!("p.company_id", $environment, "p.series"),
            " AND v.last_number >= ",
            $counter,
            ") n WHERE NOT EXISTS (SELECT 1 ",
            live_voidings!("p.company_id", $environment, "p.series"),
            " AND n.number BETWEEN v.first_number AND v.last_number))"
        )
    };
}

pub(super) const HIGHEST_ISSUED_NUMBER: &str = "SELECT max(i.number::bigint)
     FROM fiscal.invoices i
     WHERE i.company_id = $1 AND i.direction = 'issued' AND i.environment = $2
       AND i.series = $3::integer::text";

/// The number an issue would take with the counter at `$4`, by the same rule it uses.
pub(super) const NEXT_FREE_NUMBER: &str = concat!(
    "SELECT ",
    next_free_number!("$4::bigint", "$2"),
    " FROM (SELECT $1::uuid AS company_id, $3::integer AS series) p"
);
