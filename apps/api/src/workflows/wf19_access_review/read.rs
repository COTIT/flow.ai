//! WF-19 reads (read-only; `search_read` / GET only, A-Q9): one entity's users and their groups or
//! roles, one `user_grant` record per user × group (`ext_id` `<user>:<group>`, `parent_ext_id` =
//! user id, `state` `active` / `inactive`; raw = user name, e-mail, group name only). A user with
//! no group gives no record. NetSuite employee roles are UNVERIFIED (W2-L12): the run says so.

use std::collections::BTreeMap;

use serde_json::{Value, json};

use crate::{
    integrations::{
        capability::{ErrorClass, ProviderError},
        fetch::{self, encode},
        providers::{
            erpnext,
            netsuite::{self, RECORD_PATH},
            odoo, zoho,
        },
        snapshot::NewRecord,
    },
    workflows::{
        wf05_report::{
            Limits,
            read::{RECORD_CAP, Tally, id_text, odoo_rows, text, unreadable},
        },
        wf11_customer_view::{fetch::Fetched, read::blank},
    },
};

/// One user × group record.
pub fn grant(
    user: &str,
    group: &str,
    name: Option<String>,
    email: Option<String>,
    group_label: Option<String>,
    active: bool,
) -> NewRecord {
    let mut r = blank("user_grant", format!("{user}:{group}"));
    r.parent_ext_id = Some(user.to_owned());
    r.state = Some(if active { "active" } else { "inactive" }.into());
    r.raw = json!({ "name": name, "email": email, "grant_label": group_label });
    r
}

// ---------- Odoo 19 (`res.users.group_ids`, renamed from `groups_id` in 19) ----------

/// Internal users of company `scope` (active and archived) with their explicit groups.
pub async fn odoo(c: &odoo::Client, scope: &str, lim: &Limits) -> Result<Fetched, ProviderError> {
    let co: i64 = scope.parse().map_err(|_| unreadable("company id"))?;
    let mut t = Tally::default();
    let users = odoo_rows(
        c,
        "res.users",
        json!([
            ["share", "=", false],
            ["company_ids", "in", [co]],
            ["active", "in", [true, false]]
        ]),
        &["name", "login", "email", "active", "group_ids"],
        lim,
        &mut t,
    )
    .await?;
    let ids: Vec<i64> = users
        .iter()
        .flat_map(|u| u["group_ids"].as_array().cloned().unwrap_or_default())
        .filter_map(|g| g.as_i64())
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .collect();
    let groups: BTreeMap<i64, Option<String>> = if ids.is_empty() {
        BTreeMap::new()
    } else {
        odoo_rows(
            c,
            "res.groups",
            json!([["id", "in", ids]]),
            &["name"],
            lim,
            &mut t,
        )
        .await?
        .iter()
        .filter_map(|g| Some((g["id"].as_i64()?, text(&g["name"]))))
        .collect()
    };
    let mut records = vec![];
    for u in &users {
        let id = u["id"].as_i64().ok_or_else(|| unreadable("user id"))?;
        let email = text(&u["email"]).or_else(|| text(&u["login"]));
        let active = u["active"].as_bool().unwrap_or(true);
        for g in u["group_ids"].as_array().into_iter().flatten() {
            let Some(g) = g.as_i64() else { continue };
            records.push(grant(
                &id.to_string(),
                &g.to_string(),
                text(&u["name"]),
                email.clone(),
                groups.get(&g).cloned().flatten(),
                active,
            ));
        }
    }
    Ok(Fetched { records, tally: t }.done())
}

// ---------- ERPNext (`User` + child table `Has Role`, read through each User doc) ----------

/// System users with their roles (one User doc read per user; roles live in its child table).
pub async fn erpnext(c: &erpnext::Client, lim: &Limits) -> Result<Fetched, ProviderError> {
    let mut f = Fetched::default();
    let users = c
        .pages(
            "User",
            &json!(["name", "full_name", "enabled"]),
            &json!([["user_type", "=", "System User"]]),
            "name asc",
            lim.ceiling,
        )
        .await?;
    f.take(&users);
    for u in &users.rows {
        let Some(id) = text(&u["name"]) else { continue };
        // Administrator and Guest are Frappe built-ins, not people
        if matches!(id.as_str(), "Administrator" | "Guest") {
            continue;
        }
        if f.tally.pages >= RECORD_CAP {
            f.tally.partial = f.tally.partial.or(Some(fetch::Partial::PageLimit));
            break;
        }
        f.tally.pages += 1;
        let doc = c.get_doc("User", &id).await?;
        let active = doc["enabled"].as_i64().or(u["enabled"].as_i64()) != Some(0);
        let email = text(&doc["email"]).or_else(|| Some(id.clone()));
        for r in doc["roles"].as_array().into_iter().flatten() {
            let Some(role) = text(&r["role"]) else {
                continue;
            };
            f.records.push(grant(
                &id,
                &role,
                text(&doc["full_name"]).or_else(|| text(&u["full_name"])),
                email.clone(),
                Some(role.clone()),
                active,
            ));
        }
    }
    Ok(f.done())
}

// ---------- Zoho Inventory (`GET /users`, `user_role` is a label) ----------

/// Zoho `GET /users` row: one grant (its role), or `None` without a role.
pub fn zoho_user(row: &Value) -> Result<Option<NewRecord>, ProviderError> {
    let id = id_text(&row["user_id"]).ok_or_else(|| unreadable("user_id"))?;
    let Some(role) = text(&row["user_role"]) else {
        return Ok(None);
    };
    let active = text(&row["status"]).is_some_and(|s| s.eq_ignore_ascii_case("active"));
    Ok(Some(grant(
        &id,
        &role,
        text(&row["name"]),
        text(&row["email"]),
        Some(role.clone()),
        active,
    )))
}

/// Zoho users of the organisation (list scan; the daily budget still applies).
pub async fn zoho(c: &zoho::Client, max_calls: usize) -> Result<Fetched, ProviderError> {
    let mut f = Fetched::default();
    let list = c
        .pages("/users", "users", &[], zoho::PER_PAGE, max_calls)
        .await?;
    f.take(&list);
    for r in &list.rows {
        if let Some(g) = zoho_user(r)? {
            f.records.push(g);
        }
    }
    Ok(f.done())
}

// ---------- NetSuite (`employee` + `roles` sublist; UNVERIFIED, W2-L12) ----------

/// NetSuite `employee` body with its expanded `roles` sublist (`selectedRole`), shape as the REST
/// record docs describe (UNVERIFIED, W2-L12).
pub fn netsuite_employee(b: &Value) -> Result<Vec<NewRecord>, ProviderError> {
    let id = id_text(&b["id"]).ok_or_else(|| unreadable("employee id"))?;
    let name = text(&b["entityId"]).or_else(|| {
        let n = [text(&b["firstName"]), text(&b["lastName"])]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" ");
        (!n.is_empty()).then_some(n)
    });
    let active = b["isInactive"].as_bool() != Some(true);
    Ok(b["roles"]["items"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|r| {
            let role = &r["selectedRole"];
            let rid = role.get("id").and_then(id_text)?;
            Some(grant(
                &id,
                &rid,
                name.clone(),
                text(&b["email"]),
                role.get("refName").and_then(text),
                active,
            ))
        })
        .collect())
}

/// Active NetSuite employees of subsidiary `scope`, each read with its roles.
pub async fn netsuite(
    c: &netsuite::Client,
    scope: &str,
    lim: &Limits,
) -> Result<Fetched, ProviderError> {
    let mut f = Fetched::default();
    let list =
        fetch::netsuite_pages_capped(c, "employee", "isInactive IS false", lim.page, lim.ceiling)
            .await?;
    f.take(&list);
    for item in &list.rows {
        if f.tally.pages >= RECORD_CAP {
            f.tally.partial = f.tally.partial.or(Some(fetch::Partial::PageLimit));
            break;
        }
        let id = id_text(&item["id"]).ok_or_else(|| unreadable("record id"))?;
        f.tally.pages += 1;
        let url = format!(
            "{RECORD_PATH}/employee/{}?expandSubResources=true",
            encode(&id)
        );
        let b = match c.get_json(&url).await {
            Ok(b) => b,
            Err(e) if e.class == ErrorClass::NotFound => continue,
            Err(e) => return Err(e),
        };
        let sub = b["subsidiary"].get("id").and_then(id_text);
        if sub.as_deref().is_none_or(|s| s == scope) {
            f.records.extend(netsuite_employee(&b)?);
        }
    }
    Ok(f.done())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grant_keys_user_and_group_and_keeps_only_names() {
        let g = grant(
            "7",
            "12",
            Some("Jane".into()),
            Some("j@x.io".into()),
            Some("Purchase".into()),
            false,
        );
        assert_eq!(g.ext_id, "7:12");
        assert_eq!(g.parent_ext_id.as_deref(), Some("7"));
        assert_eq!(g.state.as_deref(), Some("inactive"));
        assert_eq!(
            g.raw,
            json!({"name": "Jane", "email": "j@x.io", "grant_label": "Purchase"})
        );
    }

    #[test]
    fn zoho_and_netsuite_rows_map_roles() {
        let z = json!({"user_id": "460000000032001", "name": "Jane", "email": "j@x.io",
                       "user_role": "admin", "status": "inactive"});
        let g = zoho_user(&z).unwrap().unwrap();
        assert_eq!(g.ext_id, "460000000032001:admin");
        assert_eq!(g.state.as_deref(), Some("inactive"));
        assert!(zoho_user(&json!({"user_id": "1"})).unwrap().is_none());
        let n = netsuite_employee(&json!({"id": "88", "entityId": "Jane Achieng",
            "email": "j@x.io", "isInactive": false,
            "roles": {"items": [{"selectedRole": {"id": "3", "refName": "Administrator"}}]}}))
        .unwrap();
        assert_eq!(n.len(), 1);
        assert_eq!(n[0].ext_id, "88:3");
        assert_eq!(n[0].raw["grant_label"], "Administrator");
        assert_eq!(n[0].state.as_deref(), Some("active"));
    }
}
