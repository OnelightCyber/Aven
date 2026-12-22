//! The person's addresses, for the forms that ask for one. They are sealed
//! like the vault, in a file of their own beside it, kept on this computer
//! only and never logged. No card number has a place here.

use serde::{Deserialize, Serialize};
use tauri::WebviewWindow;
use zeroize::Zeroizing;

use crate::vault::{bounded, new_id, now, off_thread, with_sealed, ADDRESSES};
use crate::{authorize, CallerPolicy};

/// A person has a few; more would only make the offer long.
const MAX_ADDRESSES: usize = 50;
const MAX_FIELD: usize = 200;

/// An address, as the settings page lists and changes it.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize, specta::Type)]
pub(crate) struct AddressV1 {
    /// Empty for one that is not kept yet.
    id: String,
    /// What the person calls it, such as Home.
    label: String,
    given: String,
    family: String,
    organization: String,
    line1: String,
    line2: String,
    postal: String,
    city: String,
    region: String,
    /// A two-letter country code, or empty.
    country: String,
    phone: String,
    email: String,
}

#[derive(Debug, Default, Deserialize, Serialize)]
struct Book {
    #[serde(default)]
    addresses: Vec<Kept>,
}

#[derive(Debug, Deserialize, Serialize)]
struct Kept {
    #[serde(flatten)]
    address: Fields,
    updated: f64,
}

/// The stored form reads what an older or newer Aven wrote: a field it does
/// not have is empty.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
struct Fields {
    #[serde(default)]
    id: String,
    #[serde(default)]
    label: String,
    #[serde(default)]
    given: String,
    #[serde(default)]
    family: String,
    #[serde(default)]
    organization: String,
    #[serde(default)]
    line1: String,
    #[serde(default)]
    line2: String,
    #[serde(default)]
    postal: String,
    #[serde(default)]
    city: String,
    #[serde(default)]
    region: String,
    #[serde(default)]
    country: String,
    #[serde(default)]
    phone: String,
    #[serde(default)]
    email: String,
}

impl Drop for Fields {
    fn drop(&mut self) {
        use zeroize::Zeroize as _;
        for field in [
            &mut self.given,
            &mut self.family,
            &mut self.organization,
            &mut self.line1,
            &mut self.line2,
            &mut self.postal,
            &mut self.city,
            &mut self.region,
            &mut self.phone,
            &mut self.email,
        ] {
            field.zeroize();
        }
    }
}

fn field(text: &str) -> String {
    bounded(text).trim().chars().take(MAX_FIELD).collect()
}

/// A country's two-letter code, or nothing.
fn country(text: &str) -> String {
    let text = text.trim();
    if text.len() == 2 && text.bytes().all(|c| c.is_ascii_alphabetic()) {
        text.to_ascii_uppercase()
    } else {
        String::new()
    }
}

/// An address as it is kept, or none when it says nothing to fill.
fn checked(address: &AddressV1, id: String) -> Option<Fields> {
    let fields = Fields {
        id,
        label: field(&address.label),
        given: field(&address.given),
        family: field(&address.family),
        organization: field(&address.organization),
        line1: field(&address.line1),
        line2: field(&address.line2),
        postal: field(&address.postal),
        city: field(&address.city),
        region: field(&address.region),
        country: country(&address.country),
        phone: field(&address.phone),
        email: field(&address.email),
    };
    let says_something = [
        &fields.given,
        &fields.family,
        &fields.organization,
        &fields.line1,
        &fields.postal,
        &fields.city,
        &fields.phone,
        &fields.email,
    ]
    .iter()
    .any(|field| !field.is_empty());
    says_something.then_some(fields)
}

fn shown(fields: &Fields) -> AddressV1 {
    let fields = fields.clone();
    AddressV1 {
        id: fields.id.clone(),
        label: fields.label.clone(),
        given: fields.given.clone(),
        family: fields.family.clone(),
        organization: fields.organization.clone(),
        line1: fields.line1.clone(),
        line2: fields.line2.clone(),
        postal: fields.postal.clone(),
        city: fields.city.clone(),
        region: fields.region.clone(),
        country: fields.country.clone(),
        phone: fields.phone.clone(),
        email: fields.email.clone(),
    }
}

/// How an address is told from another in a short offer: what the person
/// calls it, else its first line, else the name on it.
fn title(fields: &Fields) -> String {
    let name = format!("{} {}", fields.given, fields.family);
    let place = [&fields.line1, &fields.city]
        .into_iter()
        .filter(|part| !part.is_empty())
        .cloned()
        .collect::<Vec<_>>()
        .join(", ");
    let called = [
        fields.label.as_str(),
        place.as_str(),
        name.trim(),
        fields.email.as_str(),
    ]
    .into_iter()
    .find(|text| !text.is_empty())
    .unwrap_or_default();
    called.chars().take(120).collect()
}

/// Adds an address, or changes the one with its id. Its id, or none when
/// there is no room, nothing in it, or no such address.
fn keep(book: &mut Book, address: &AddressV1, fresh: String, at: f64) -> Option<String> {
    if address.id.is_empty() {
        if book.addresses.len() >= MAX_ADDRESSES {
            return None;
        }
        book.addresses.push(Kept {
            address: checked(address, fresh.clone())?,
            updated: at,
        });
        return Some(fresh);
    }
    let known = book
        .addresses
        .iter_mut()
        .find(|kept| kept.address.id == address.id)?;
    known.address = checked(address, address.id.clone())?;
    known.updated = at;
    Some(address.id.clone())
}

/// The addresses to offer: each one's id and what to call it, the last
/// changed first.
pub(crate) fn offered(
    app: &tauri::AppHandle,
    profile: &str,
    most: usize,
) -> Result<Vec<(String, String)>, String> {
    with_sealed(app, profile, &ADDRESSES, |book: &mut Book| {
        let mut held: Vec<&Kept> = book.addresses.iter().collect();
        held.sort_by(|a, b| b.updated.total_cmp(&a.updated));
        let listed = held
            .into_iter()
            .take(most)
            .map(|kept| (kept.address.id.clone(), title(&kept.address)))
            .collect();
        Ok((listed, false))
    })
}

/// One address, as JSON for the page's script.
pub(crate) fn as_json(
    app: &tauri::AppHandle,
    profile: &str,
    id: &str,
) -> Result<Zeroizing<String>, String> {
    with_sealed(app, profile, &ADDRESSES, |book: &mut Book| {
        let kept = book
            .addresses
            .iter()
            .find(|kept| kept.address.id == id)
            .ok_or("not found")?;
        let text = serde_json::to_string(&kept.address)
            .map_err(|_| "the address cannot be read".to_owned())?;
        Ok((Zeroizing::new(text), false))
    })
}

/// Every address of the profile, by what it is called.
#[tauri::command]
#[specta::specta]
pub(crate) async fn addresses_list(
    caller: WebviewWindow,
    profile: String,
) -> Result<Vec<AddressV1>, String> {
    use tauri::Manager as _;
    if !authorize(&caller, CallerPolicy::Main, "addresses_list") {
        return Err("denied".to_owned());
    }
    let app = caller.app_handle().clone();
    off_thread(move || {
        with_sealed(&app, &profile, &ADDRESSES, |book: &mut Book| {
            let mut held: Vec<&Fields> = book.addresses.iter().map(|kept| &kept.address).collect();
            held.sort_by_cached_key(|fields| title(fields).to_lowercase());
            Ok((held.into_iter().map(shown).collect(), false))
        })
    })
    .await
}

/// Adds an address, or changes one. Returns its id.
#[tauri::command]
#[specta::specta]
pub(crate) async fn address_save(
    caller: WebviewWindow,
    profile: String,
    address: AddressV1,
) -> Result<String, String> {
    use tauri::Manager as _;
    if !authorize(&caller, CallerPolicy::Main, "address_save") {
        return Err("denied".to_owned());
    }
    let app = caller.app_handle().clone();
    off_thread(move || {
        with_sealed(&app, &profile, &ADDRESSES, |book: &mut Book| {
            let id = keep(book, &address, new_id()?, now())
                .ok_or("the address is empty, or there is no room for it")?;
            Ok((id, true))
        })
    })
    .await
}

/// Removes an address for good.
#[tauri::command]
#[specta::specta]
pub(crate) async fn address_delete(
    caller: WebviewWindow,
    profile: String,
    id: String,
) -> Result<(), String> {
    use tauri::Manager as _;
    if !authorize(&caller, CallerPolicy::Main, "address_delete") {
        return Err("denied".to_owned());
    }
    let app = caller.app_handle().clone();
    off_thread(move || {
        with_sealed(&app, &profile, &ADDRESSES, |book: &mut Book| {
            let before = book.addresses.len();
            book.addresses.retain(|kept| kept.address.id != id);
            Ok(((), book.addresses.len() != before))
        })
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn home() -> AddressV1 {
        AddressV1 {
            label: " Home ".into(),
            given: "Ada".into(),
            line1: "1 rue du Test".into(),
            city: "Lille".into(),
            country: "fr".into(),
            ..AddressV1::default()
        }
    }

    #[test]
    fn an_address_is_added_changed_and_found_by_its_id() {
        let mut book = Book::default();
        assert_eq!(keep(&mut book, &home(), "a".into(), 1.0), Some("a".into()));
        assert_eq!(book.addresses[0].address.label, "Home");
        assert_eq!(book.addresses[0].address.country, "FR");
        let moved = AddressV1 {
            id: "a".into(),
            city: "Lyon".into(),
            ..home()
        };
        assert_eq!(keep(&mut book, &moved, "b".into(), 2.0), Some("a".into()));
        assert_eq!(book.addresses.len(), 1);
        assert_eq!(book.addresses[0].address.city, "Lyon");
        let unknown = AddressV1 {
            id: "z".into(),
            ..home()
        };
        assert_eq!(keep(&mut book, &unknown, "b".into(), 3.0), None);
        assert_eq!(book.addresses.len(), 1);
    }

    #[test]
    fn an_empty_address_and_one_too_many_are_refused() {
        let mut book = Book::default();
        let empty = AddressV1 {
            label: "Home".into(),
            country: "FR".into(),
            ..AddressV1::default()
        };
        assert_eq!(keep(&mut book, &empty, "a".into(), 1.0), None);
        for n in 0..MAX_ADDRESSES {
            assert!(keep(&mut book, &home(), n.to_string(), 1.0).is_some());
        }
        assert_eq!(keep(&mut book, &home(), "more".into(), 1.0), None);
        // Changing one that is kept needs no room.
        let known = AddressV1 {
            id: "0".into(),
            ..home()
        };
        assert!(keep(&mut book, &known, "x".into(), 2.0).is_some());
    }

    #[test]
    fn what_is_kept_is_bounded_and_a_country_is_a_code() {
        let long = AddressV1 {
            city: "x".repeat(MAX_FIELD * 3),
            country: "France".into(),
            ..home()
        };
        let fields = checked(&long, "a".into()).expect("address");
        assert_eq!(fields.city.len(), MAX_FIELD);
        assert_eq!(fields.country, "");
    }

    #[test]
    fn an_offer_says_what_the_person_calls_it_first() {
        let mut fields = checked(&home(), "a".into()).expect("address");
        assert_eq!(title(&fields), "Home");
        fields.label.clear();
        assert_eq!(title(&fields), "1 rue du Test, Lille");
        fields.line1.clear();
        fields.city.clear();
        assert_eq!(title(&fields), "Ada");
    }

    #[test]
    fn a_book_written_by_another_version_still_opens() {
        let book: Book = serde_json::from_str(
            r#"{"addresses":[{"id":"a","city":"Lille","later":"x","updated":1.0}]}"#,
        )
        .expect("book");
        assert_eq!(book.addresses[0].address.city, "Lille");
        assert_eq!(book.addresses[0].address.line1, "");
    }
}
