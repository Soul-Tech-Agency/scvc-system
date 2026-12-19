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
        .filter(|(_, details)| exact(&file, details) || variant(&file, details))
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
        (
            Uuid::now_v7(),
            BankDetails::new("748", branch, number).unwrap(),
        )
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
