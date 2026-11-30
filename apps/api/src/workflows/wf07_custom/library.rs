//! WF-07 step library v1 (contracts §11.11): each library key, its kind, capability, side
//! effect, owner systems with their live gate, and the numeric outputs conditions may read.

use crate::integrations::capability::{
    CapabilityKey, FULFILLMENT_READ, INVOICE_FROM_SALES_ORDER, SALES_ORDER_LIST_CHANGED,
};

// shortcut: WF-04 / WF-06 own these consts (§11.4); swap to them in B4 C4 after their merge.
const STOCK_ON_HAND_READ: CapabilityKey = "stock_on_hand.read";
const REPLENISH_REQUEST: CapabilityKey = "replenish.request";

/// Step kinds of Spec v1.
pub const KINDS: [&str; 6] = [
    "trigger",
    "condition",
    "approval",
    "action",
    "wait_until",
    "manual_handoff",
];

/// One library entry.
#[derive(Debug)]
pub struct Entry {
    pub key: &'static str,
    pub kind: &'static str,
    pub capability: Option<CapabilityKey>,
    pub side_effect: bool,
    /// `(system, live gate)`; gate `""` = none. More than one = `params.system` picks.
    pub systems: &'static [(&'static str, &'static str)],
    /// Numeric outputs a later condition may compare.
    pub outputs: &'static [&'static str],
    /// False until the step runs here; the engine hands it to a person meanwhile.
    pub wired: bool,
}

/// Library v1. `check_stock` / `request_purchasing` are wired after WF-04 / WF-06 merge (B4 C4).
pub const LIBRARY: &[Entry] = &[
    Entry {
        key: "sales_order_created",
        kind: "trigger",
        capability: Some(SALES_ORDER_LIST_CHANGED),
        side_effect: false,
        systems: &[("odoo", "L11"), ("netsuite", "L10")],
        outputs: &["amount"],
        wired: true,
    },
    Entry {
        key: "approval",
        kind: "approval",
        capability: None,
        side_effect: false,
        systems: &[("flow", "")],
        outputs: &[],
        wired: true,
    },
    Entry {
        key: "check_stock",
        kind: "action",
        capability: Some(STOCK_ON_HAND_READ),
        side_effect: false,
        systems: &[("odoo", "L11")],
        outputs: &["short_qty"],
        wired: false,
    },
    Entry {
        key: "request_purchasing",
        kind: "action",
        capability: Some(REPLENISH_REQUEST),
        side_effect: true,
        systems: &[("odoo", "L12")],
        outputs: &[],
        wired: false,
    },
    Entry {
        key: "wait_fulfillment",
        kind: "wait_until",
        capability: Some(FULFILLMENT_READ),
        side_effect: false,
        systems: &[("odoo", "L11"), ("netsuite", "L13")],
        outputs: &["done_deliveries"],
        wired: true,
    },
    Entry {
        key: "invoice_after_fulfillment",
        kind: "action",
        capability: Some(INVOICE_FROM_SALES_ORDER),
        side_effect: true,
        systems: &[("netsuite", "L14")],
        outputs: &[],
        wired: true,
    },
    Entry {
        key: "manual_handoff",
        kind: "manual_handoff",
        capability: None,
        side_effect: false,
        systems: &[("flow", "")],
        outputs: &[],
        wired: true,
    },
];

/// Live gates whose README row says `passed`. Kept equal to the README by a test.
pub const PASSED_GATES: &[&str] = &["L1", "L11", "L12"];

/// The entry for a library key.
pub fn find(key: &str) -> Option<&'static Entry> {
    LIBRARY.iter().find(|e| e.key == key)
}

/// The gate of `entry` on `system` (`None` for Flow steps).
pub fn gate(entry: &Entry, system: &str) -> Option<&'static str> {
    entry
        .systems
        .iter()
        .find(|(s, _)| *s == system)
        .map(|(_, g)| *g)
        .filter(|g| !g.is_empty())
}

/// True when `gate` passed live.
pub fn passed(gate: Option<&str>) -> bool {
    gate.is_none_or(|g| PASSED_GATES.contains(&g))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `| L14 | … | passed …` rows of the README gate table.
    fn readme_passed() -> Vec<String> {
        include_str!("../../../../../docs/integrations/README.md")
            .lines()
            .filter_map(|l| {
                let cells: Vec<&str> = l.split('|').map(str::trim).collect();
                let gate = cells.get(1)?;
                let ok = gate.starts_with('L')
                    && gate[1..].chars().all(|c| c.is_ascii_digit())
                    && cells.get(4)?.starts_with("passed");
                ok.then(|| (*gate).to_owned())
            })
            .collect()
    }

    #[test]
    fn wf07_library_gates_match_readme() {
        let readme = readme_passed();
        for g in PASSED_GATES {
            assert!(readme.contains(&g.to_string()), "{g} not passed in README");
        }
        for e in LIBRARY {
            for (_, g) in e.systems {
                if !g.is_empty() {
                    assert_eq!(
                        readme.contains(&g.to_string()),
                        PASSED_GATES.contains(g),
                        "{} gate {g}",
                        e.key
                    );
                }
            }
        }
    }

    #[test]
    fn library_kinds_are_spec_kinds() {
        for e in LIBRARY {
            assert!(KINDS.contains(&e.kind), "{}", e.key);
            assert!(!e.systems.is_empty());
        }
        assert!(find("invoice_after_fulfillment").unwrap().side_effect);
        assert_eq!(
            gate(find("wait_fulfillment").unwrap(), "netsuite"),
            Some("L13")
        );
        assert_eq!(gate(find("approval").unwrap(), "flow"), None);
        assert!(passed(None) && passed(Some("L11")) && !passed(Some("L14")));
    }
}
