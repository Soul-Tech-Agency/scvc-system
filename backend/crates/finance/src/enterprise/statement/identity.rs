use uuid::Uuid;

use super::ofx::{OfxAccount, Unreadable};
use crate::enterprise::entities::account::BankDetails;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Identity {
    Matches,
    WrongAccount,
}

struct Digits {
    bank: String,
    branch: Option<String>,
    account: String,
    raw_account: String,
}

fn digits(text: &str) -> String {
    let only: String = text.chars().filter(char::is_ascii_digit).collect();
    only.trim_start_matches('0').to_string()
}

fn raw_digits(text: &str) -> String {
    text.chars().filter(char::is_ascii_digit).collect()
}

fn check_digit_forms(text: &str) -> Vec<String> {
    let full = raw_digits(text);
    let mut shorter = full.clone();
    let mut forms = vec![full];
    if shorter.pop().is_some() {
        forms.push(shorter);
    }
    forms
}

fn without_last(normalized: &str) -> Option<String> {
    let mut shorter = normalized.to_string();
    shorter.pop()?;
    let shorter = shorter.trim_start_matches('0');
    (!shorter.is_empty()).then(|| shorter.to_string())
}

fn one_sided(file: &str, account: &str) -> bool {
    file == account
        || without_last(account).as_deref() == Some(file)
        || without_last(file).as_deref() == Some(account)
}

fn file_digits(file: &OfxAccount) -> Result<Digits, Unreadable> {
    let bank = digits(&file.bank_id);
    let account = digits(&file.account_id);
    let branch = file.branch_id.as_deref().map(digits);
    if bank.is_empty() || account.is_empty() || branch.as_deref().is_some_and(str::is_empty) {
        return Err(Unreadable::NoAccount);
    }
    Ok(Digits {
        bank,
        branch,
        account,
        raw_account: if file
            .account_id
            .chars()
            .all(|character| character.is_ascii_digit())
        {
            file.account_id.clone()
        } else {
            String::new()
        },
    })
}

fn joined(branch: &str, number: &str) -> String {
    digits(&format!("{}{}", raw_digits(branch), raw_digits(number)))
}

fn exact(file: &Digits, details: &BankDetails) -> bool {
    if file.bank != digits(details.bank_code()) {
        return false;
    }
    let number = digits(details.number());
    match &file.branch {
        Some(branch) => *branch == digits(details.branch()) && file.account == number,
        None => {
            file.account == number || file.account == joined(details.branch(), details.number())
        }
    }
}

fn variant(file: &Digits, details: &BankDetails) -> bool {
    if file.bank != digits(details.bank_code()) {
        return false;
    }
    let number = digits(details.number());
    match &file.branch {
        Some(branch) => {
            one_sided(branch, &digits(details.branch())) && one_sided(&file.account, &number)
        }
        None => {
            let concatenations = check_digit_forms(details.branch())
                .iter()
                .flat_map(|branch| {
                    check_digit_forms(details.number())
                        .into_iter()
                        .map(move |number| joined(branch, &number))
                })
                .filter(|form| !form.is_empty())
                .any(|form| form == file.account);
            one_sided(&file.account, &number)
                || concatenations
                || without_last(&file.account)
                    .is_some_and(|shorter| shorter == joined(details.branch(), details.number()))
        }
    }
}

const SICREDI: &str = "748";
const SICREDI_ACCTID_DIGITS: usize = 16;

fn sicredi_padded(file: &Digits, details: &BankDetails) -> bool {
    if file.bank != SICREDI || digits(details.bank_code()) != SICREDI || file.branch.is_some() {
        return false;
    }
    let raw = &file.raw_account;
    if raw.len() != SICREDI_ACCTID_DIGITS {
        return false;
    }
    let branch = digits(details.branch());
    let number = digits(details.number());
    !branch.is_empty()
        && !number.is_empty()
        && raw
            .strip_prefix(branch.as_str())
            .is_some_and(|rest| digits(rest) == number)
}

pub fn same_account(
    file: &OfxAccount,
    account_id: Uuid,
    accounts: &[(Uuid, BankDetails)],
) -> Result<Identity, Unreadable> {
    let file = file_digits(file)?;
    let Some((_, target)) = accounts.iter().find(|(id, _)| *id == account_id) else {
        return Ok(Identity::WrongAccount);
    };
    if exact(&file, target) {
        return Ok(Identity::Matches);
    }
    let matching: Vec<Uuid> = accounts
        .iter()
        .filter(|(_, details)| {
            exact(&file, details) || variant(&file, details) || sicredi_padded(&file, details)
        })
        .map(|(id, _)| *id)
        .collect();
    Ok(if matching == [account_id] {
        Identity::Matches
    } else {
        Identity::WrongAccount
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(bank: &str, branch: Option<&str>, account: &str) -> OfxAccount {
        OfxAccount {
            bank_id: bank.to_string(),
            branch_id: branch.map(str::to_string),
            account_id: account.to_string(),
        }
    }

    fn account(branch: &str, number: &str) -> (Uuid, BankDetails) {
        bank_account("748", branch, number)
    }

    fn bank_account(bank: &str, branch: &str, number: &str) -> (Uuid, BankDetails) {
        (
            Uuid::now_v7(),
            BankDetails::new(bank, branch, number).unwrap(),
        )
    }

    const PADDED: &str = "1230000000045678";

    #[test]
    fn sicredi_matches_the_stripped_branch_then_the_zero_padded_account() {
        let accounts = [account("0123", "04567-8"), account("0999", "11111-1")];
        assert_eq!(
            same_account(&file("748", None, PADDED), accounts[0].0, &accounts),
            Ok(Identity::Matches)
        );
    }

    #[test]
    fn sicredi_refuses_another_account_at_the_same_branch() {
        let accounts = [account("0123", "09876-5")];
        assert_eq!(
            same_account(&file("748", None, PADDED), accounts[0].0, &accounts),
            Ok(Identity::WrongAccount)
        );
    }

    #[test]
    fn sicredi_refuses_the_same_account_at_another_branch() {
        for branch in ["0456", "0012", "1234", "0001"] {
            let accounts = [account(branch, "04567-8")];
            assert_eq!(
                same_account(&file("748", None, PADDED), accounts[0].0, &accounts),
                Ok(Identity::WrongAccount),
                "{branch}"
            );
        }
    }

    #[test]
    fn sicredi_refuses_when_another_company_account_matches_through_the_padding_too() {
        let accounts = [account("0123", "04567-8"), account("1230", "4567-8")];
        assert_eq!(
            same_account(&file("748", None, PADDED), accounts[0].0, &accounts),
            Ok(Identity::WrongAccount)
        );
    }

    #[test]
    fn sicredi_refuses_a_branch_followed_by_zeros_unless_the_sixteen_digits_coincide() {
        let accounts = [account("0012", "04567-8")];
        for acctid in ["12000000000045678", "120000000045678", "120045678"] {
            assert_eq!(
                same_account(&file("748", None, acctid), accounts[0].0, &accounts),
                Ok(Identity::WrongAccount),
                "{acctid}"
            );
        }
        let both = [account("0012", "04567-8"), account("0120", "04567-8")];
        assert_eq!(
            same_account(&file("748", None, "1200000000045678"), both[0].0, &both),
            Ok(Identity::WrongAccount)
        );
    }

    #[test]
    fn sicredi_needs_exactly_sixteen_digits() {
        let accounts = [account("0123", "04567-8")];
        for acctid in ["12345678", "12300000000045678", "123000000045678"] {
            assert_eq!(
                same_account(&file("748", None, acctid), accounts[0].0, &accounts),
                Ok(Identity::WrongAccount),
                "{acctid}"
            );
        }
        assert_eq!(
            same_account(&file("748", None, PADDED), accounts[0].0, &accounts),
            Ok(Identity::Matches)
        );
    }

    #[test]
    fn another_bank_with_the_same_digit_layout_is_still_refused() {
        let accounts = [bank_account("001", "0123", "04567-8")];
        assert_eq!(
            same_account(&file("001", None, PADDED), accounts[0].0, &accounts),
            Ok(Identity::WrongAccount)
        );
    }

    #[test]
    fn sicredi_with_a_branchid_keeps_the_branch_and_number_rule() {
        let accounts = [account("0123", "04567-8")];
        assert_eq!(
            same_account(&file("748", Some("0123"), PADDED), accounts[0].0, &accounts),
            Ok(Identity::WrongAccount)
        );
        assert_eq!(
            same_account(
                &file("748", Some("0123"), "0000000045678"),
                accounts[0].0,
                &accounts
            ),
            Ok(Identity::Matches)
        );
    }

    fn padded_verdict(branch: &str, number: &str, acct: &str) -> Result<Identity, Unreadable> {
        let accounts = [account(branch, number)];
        same_account(&file("748", None, acct), accounts[0].0, &accounts)
    }

    #[test]
    fn sicredi_padding_refuses_every_split_that_is_not_the_branch_then_the_number() {
        for (branch, number, acct) in [
            ("0123", "04567-8", "12300000000456789"),
            ("0123", "04567-8", "1230000000045679"),
            ("0123", "04567-8", "9990000000045678"),
            ("0123", "04567-8", "123"),
            ("0123", "04567-8", "1234567"),
            ("0123", "04567-8", "4567812300000000"),
            ("0123", "04567-8", "1239000000045678"),
            ("0012", "04567-8", "1230000000045678"),
            ("1234", "04567-8", "1230000000045678"),
        ] {
            assert_eq!(
                padded_verdict(branch, number, acct),
                Ok(Identity::WrongAccount),
                "{branch} {number} {acct}"
            );
        }
    }

    #[test]
    fn sicredi_padding_refuses_a_branch_or_number_without_digits() {
        for (branch, number) in [
            ("0", "04567-8"),
            ("0000", "04567-8"),
            ("0123", "000"),
            ("-", "9"),
        ] {
            assert_eq!(
                padded_verdict(branch, number, "1230000000045678"),
                Ok(Identity::WrongAccount),
                "{branch} {number}"
            );
        }
    }

    #[test]
    fn sicredi_padding_accepts_only_a_sixteen_digit_acctid() {
        assert_eq!(
            padded_verdict("0001", "04567-8", "1000000000045678"),
            Ok(Identity::Matches)
        );
        assert_eq!(
            padded_verdict("123", "4567-8", "1230000000045678"),
            Ok(Identity::Matches)
        );
        for acctid in ["1000000045678", "123000000045678", "12300000000045678"] {
            assert_eq!(
                padded_verdict("0123", "04567-8", acctid),
                Ok(Identity::WrongAccount),
                "{acctid}"
            );
        }
    }

    #[test]
    fn sicredi_padding_cannot_tell_a_branch_followed_by_zeros_apart_without_the_other_account() {
        assert_eq!(
            padded_verdict("0012", "04567-8", "1200000000045678"),
            Ok(Identity::Matches)
        );
        assert_eq!(
            padded_verdict("0120", "04567-8", "1200000000045678"),
            Ok(Identity::Matches)
        );
        for acctid in ["120000000045678", "12000000000045678", "120045678"] {
            assert_eq!(
                padded_verdict("0012", "04567-8", acctid),
                Ok(Identity::WrongAccount),
                "{acctid}"
            );
        }
        let both = [account("0012", "04567-8"), account("0120", "04567-8")];
        for (id, _) in &both {
            assert_eq!(
                same_account(&file("748", None, "1200000000045678"), *id, &both),
                Ok(Identity::WrongAccount)
            );
        }
    }

    #[test]
    fn sicredi_padding_refuses_an_acctid_with_spaces_or_dashes() {
        for acctid in [
            "123 0000000045678",
            "123-0000000045678",
            " 1230000000045678",
        ] {
            assert_eq!(
                padded_verdict("0123", "04567-8", acctid),
                Ok(Identity::WrongAccount),
                "{acctid}"
            );
        }
    }

    #[test]
    fn sicredi_padding_refuses_an_acctid_with_a_digit_swapped_for_a_letter() {
        assert_eq!(
            padded_verdict("0123", "04567-8", "123000000004567X"),
            Ok(Identity::WrongAccount)
        );
        assert_eq!(
            padded_verdict("0123", "04567-8", "1230000000045678"),
            Ok(Identity::Matches)
        );
    }

    #[test]
    fn sicredi_padding_refuses_an_account_whose_number_has_an_x_check_digit() {
        assert_eq!(
            padded_verdict("0123", "04567-X", "1230000000045678"),
            Ok(Identity::WrongAccount)
        );
    }

    #[test]
    fn sicredi_padding_refuses_an_over_long_acctid() {
        let long = format!("123{}45678", "0".repeat(40));
        assert_eq!(
            padded_verdict("0123", "04567-8", &long),
            Ok(Identity::WrongAccount)
        );
    }

    #[test]
    fn sicredi_padding_does_not_apply_when_the_account_is_not_bank_748() {
        let accounts = [bank_account("756", "0123", "04567-8")];
        assert_eq!(
            same_account(&file("748", None, PADDED), accounts[0].0, &accounts),
            Ok(Identity::WrongAccount)
        );
        assert_eq!(
            same_account(&file("756", None, PADDED), accounts[0].0, &accounts),
            Ok(Identity::WrongAccount)
        );
    }

    #[test]
    fn sicredi_padding_refuses_the_target_when_a_sibling_matches_exactly_and_the_sibling_keeps_its_exact_match()
     {
        let accounts = [
            account("0123", "04567-8"),
            account("0777", "1230000000045678"),
        ];
        assert_eq!(
            same_account(&file("748", None, PADDED), accounts[0].0, &accounts),
            Ok(Identity::WrongAccount)
        );
        assert_eq!(
            same_account(&file("748", None, PADDED), accounts[1].0, &accounts),
            Ok(Identity::Matches)
        );
    }

    #[test]
    fn sicredi_padding_is_not_blocked_by_an_unrelated_sibling() {
        let accounts = [account("0123", "04567-8"), account("0123", "09876-5")];
        assert_eq!(
            same_account(&file("748", None, PADDED), accounts[0].0, &accounts),
            Ok(Identity::Matches)
        );
        assert_eq!(
            same_account(&file("748", None, PADDED), accounts[1].0, &accounts),
            Ok(Identity::WrongAccount)
        );
    }

    const SYNTHETIC: &str = "0000000101234567";

    #[test]
    fn refuses_a_file_without_bank_or_account_digits() {
        let accounts = [account("0101", "23456-7")];
        for file in [
            file("748", None, "0000000000000000"),
            file("", None, SYNTHETIC),
            file("748", Some("---"), SYNTHETIC),
            file("748", None, "abc"),
        ] {
            assert_eq!(
                same_account(&file, accounts[0].0, &accounts),
                Err(Unreadable::NoAccount)
            );
        }
    }

    #[test]
    fn matches_the_exact_account_number() {
        let accounts = [account("0101", "101234567")];
        assert_eq!(
            same_account(&file("748", None, SYNTHETIC), accounts[0].0, &accounts),
            Ok(Identity::Matches)
        );
    }

    #[test]
    fn matches_branch_and_number_concatenated_without_branchid() {
        let accounts = [account("0101", "23456-7")];
        assert_eq!(
            same_account(&file("748", None, SYNTHETIC), accounts[0].0, &accounts),
            Ok(Identity::Matches)
        );
    }

    #[test]
    fn matches_a_check_digit_variant_only_when_one_account_matches() {
        let single = [account("0101", "10123456"), account("0200", "999")];
        assert_eq!(
            same_account(&file("748", None, SYNTHETIC), single[0].0, &single),
            Ok(Identity::Matches)
        );
        let twice = [account("0101", "10123456"), account("0300", "1012345678")];
        assert_eq!(
            same_account(&file("748", None, SYNTHETIC), twice[0].0, &twice),
            Ok(Identity::WrongAccount)
        );
    }

    #[test]
    fn refuses_another_account() {
        let accounts = [account("0202", "7654321"), account("0202", "34567")];
        for (id, _) in &accounts {
            assert_eq!(
                same_account(&file("748", None, SYNTHETIC), *id, &accounts),
                Ok(Identity::WrongAccount)
            );
        }
    }

    #[test]
    fn refuses_another_bank() {
        let accounts = [account("0101", "101234567")];
        assert_eq!(
            same_account(&file("001", None, SYNTHETIC), accounts[0].0, &accounts),
            Ok(Identity::WrongAccount)
        );
    }

    #[test]
    fn compares_branch_and_number_apart_when_the_file_has_a_branch() {
        let accounts = [account("0101-5", "23456-7")];
        assert_eq!(
            same_account(
                &file("748", Some("0101"), "0234567"),
                accounts[0].0,
                &accounts
            ),
            Ok(Identity::Matches)
        );
        assert_eq!(
            same_account(
                &file("748", Some("0102"), "234567"),
                accounts[0].0,
                &accounts
            ),
            Ok(Identity::WrongAccount)
        );
    }

    #[test]
    fn checks_the_masked_sample_as_unreadable() {
        let accounts = [account("0101", "23456-7")];
        assert_eq!(
            same_account(
                &file("748", None, "0000000000000000"),
                accounts[0].0,
                &accounts
            ),
            Err(Unreadable::NoAccount)
        );
    }

    #[test]
    fn refuses_a_file_whose_check_digit_differs_from_the_only_account() {
        let accounts = [account("0101", "23456-8")];
        assert_eq!(
            same_account(
                &file("748", Some("0101"), "234567"),
                accounts[0].0,
                &accounts
            ),
            Ok(Identity::WrongAccount)
        );
        assert_eq!(
            same_account(&file("748", None, "1234567"), accounts[0].0, &accounts),
            Ok(Identity::WrongAccount)
        );
    }

    #[test]
    fn refuses_a_file_of_a_company_account_that_is_not_the_target() {
        let accounts = [account("0101", "23456-7"), account("0101", "99999-9")];
        assert_eq!(
            same_account(
                &file("748", Some("0101"), "999999"),
                accounts[0].0,
                &accounts
            ),
            Ok(Identity::WrongAccount)
        );
    }

    #[test]
    fn refuses_a_target_that_is_not_a_bank_account_of_the_company() {
        let accounts = [account("0101", "23456-7")];
        assert_eq!(
            same_account(
                &file("748", Some("0101"), "234567"),
                Uuid::now_v7(),
                &accounts
            ),
            Ok(Identity::WrongAccount)
        );
    }

    #[test]
    fn ignores_leading_zeros_and_punctuation_on_both_sides() {
        let accounts = [account("00101", "0023456-7")];
        assert_eq!(
            same_account(
                &file("0748", Some("0101"), "000234.567"),
                accounts[0].0,
                &accounts
            ),
            Ok(Identity::Matches)
        );
    }
}
