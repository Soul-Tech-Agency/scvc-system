# Calendar

`shared_kernel::calendar` is pure (no I/O, no tables). ADR 0015, decision 5.

```rust
pub enum BusinessWeek { MondayToSaturday, MondayToFriday }
pub fn easter_sunday(year: i32) -> Option<NaiveDate>;
pub fn national_holidays(year: i32) -> Option<BTreeSet<NaiveDate>>;
pub fn banking_holidays(year: i32) -> Option<BTreeSet<NaiveDate>>;
pub fn is_business_day(date: NaiveDate, week: BusinessWeek, holidays: &BTreeSet<NaiveDate>) -> bool;
pub fn nth_business_day(year: i32, month: u32, n: u32, week: BusinessWeek, holidays: &BTreeSet<NaiveDate>) -> Option<NaiveDate>;
```

- `national_holidays`: 01/01, 21/04, 01/05, 07/09, 12/10, 02/11, 15/11, 20/11 (Lei 14.759/2023, only from 2024), 25/12 and Sexta-feira Santa (Easter minus 2 days). Carnival and Corpus Christi are *pontos facultativos* and count as business days.
- `banking_holidays`: the national set plus Carnival Monday and Tuesday and Corpus Christi. `finance` keeps its own calendar for now; moving `add_business_days` here is a follow-up.
- Salary due date of a CLT employee: `nth_business_day(y, m, 5, MondayToSaturday, &national_holidays(y)?)`.
- `nth_business_day` returns `None` for `n == 0`, an invalid month, or a month with fewer than `n` business days. It also returns `None` when `holidays` holds a date of another year: pass the set of the month's own year.
- `easter_sunday`, `national_holidays` and `banking_holidays` return `None` outside `SUPPORTED_YEARS` (1583 to 9999) instead of a wrong date.
- A new federal holiday is a code change with a test.
