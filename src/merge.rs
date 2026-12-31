//! Saving a configuration file that something else may have changed since it
//! was read: a second window of this app, or the GUI that shares the files.
//!
//! What was loaded (`base`), what is about to be saved (`ours`) and what is on
//! disk now (`theirs`) are compared, so that only our own changes are applied.
//! Writing `ours` as it stood used to take back every repository registered in
//! the other window meanwhile.

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};

/// Three-way merge of one value; `None` means absent. Where both sides changed
/// the same thing, ours wins: it is what the user has just done.
fn merge(base: Option<&Value>, ours: Option<&Value>, theirs: Option<&Value>) -> Option<Value> {
    if ours == base {
        return theirs.cloned();
    }
    if let (Some(Value::Object(o)), Some(Value::Object(t))) = (ours, theirs) {
        let empty = Map::new();
        let b = base.and_then(Value::as_object).unwrap_or(&empty);
        let keys = o.keys().chain(t.keys().filter(|k| !o.contains_key(*k)));
        return Some(Value::Object(
            keys.filter_map(|k| Some((k.clone(), merge(b.get(k), o.get(k), t.get(k))?)))
                .collect(),
        ));
    }
    ours.cloned()
}

/// As [`merge`], for a list whose entries are told apart by `key`. Ours keep
/// their order, and entries added elsewhere follow them.
fn merge_entries(
    base: &[Value],
    ours: &[Value],
    theirs: &[Value],
    key: impl Fn(&Value) -> String,
) -> Vec<Value> {
    let find = |list: &'_ [Value], k: &str| list.iter().find(|v| key(v) == k).cloned();
    let kept = ours.iter().filter_map(|o| {
        let k = key(o);
        merge(find(base, &k).as_ref(), Some(o), find(theirs, &k).as_ref())
    });
    let added = theirs.iter().filter_map(|t| {
        let k = key(t);
        if find(ours, &k).is_some() {
            return None;
        }
        merge(find(base, &k).as_ref(), None, Some(t))
    });
    kept.chain(added).collect()
}

fn to_value<T: Serialize>(value: T) -> Result<Value, String> {
    serde_json::to_value(value).map_err(|e| format!("Serialization error: {e}"))
}

fn from_value<T: DeserializeOwned>(value: Value) -> Result<T, String> {
    serde_json::from_value(value).map_err(|e| format!("Serialization error: {e}"))
}

fn entries(value: Value) -> Vec<Value> {
    match value {
        Value::Array(list) => list,
        _ => Vec::new(),
    }
}

/// Merge a list of records identified by their `id` field.
pub(crate) fn merge_records<T: Serialize + DeserializeOwned>(
    base: &[T],
    ours: &[T],
    theirs: &[T],
    id: &str,
) -> Result<Vec<T>, String> {
    let merged = merge_entries(
        &entries(to_value(base)?),
        &entries(to_value(ours)?),
        &entries(to_value(theirs)?),
        |v| v[id].to_string(),
    );
    from_value(Value::Array(merged))
}

/// Merge a settings record, field by field. `theirs` is the file as it is: a
/// field it lacks was dropped by a program that does not know it, which is not
/// a wish to reset it. `list` names a field holding a list that both sides may
/// add to.
pub(crate) fn merge_settings<T: Serialize + DeserializeOwned>(
    base: &T,
    ours: &T,
    mut theirs: Value,
    list: &str,
) -> Result<T, String> {
    let (base, ours) = (to_value(base)?, to_value(ours)?);
    if let (Some(theirs), Some(base)) = (theirs.as_object_mut(), base.as_object()) {
        for (k, v) in base {
            theirs.entry(k).or_insert_with(|| v.clone());
        }
    }
    let commands = merge_entries(
        &entries(base[list].clone()),
        &entries(ours[list].clone()),
        &entries(theirs[list].clone()),
        Value::to_string,
    );
    let mut merged = merge(Some(&base), Some(&ours), Some(&theirs)).unwrap_or(ours);
    merged[list] = Value::Array(commands);
    from_value(merged)
}

#[cfg(test)]
mod tests {
    use crate::config::Repository;

    fn repo(name: &str) -> Repository {
        Repository {
            name: name.into(),
            path: format!("/nonexistent/{name}").into(),
            group: None,
        }
    }

    fn names(repos: &[Repository]) -> Vec<&str> {
        repos.iter().map(|r| r.name.as_str()).collect()
    }

    #[test]
    fn both_sides_of_a_list_are_kept() {
        let base = [repo("a"), repo("b"), repo("c"), repo("d")];
        let mut ours = base.to_vec();
        ours.remove(0);
        ours[0].name = "renamed here".into();
        ours.push(repo("mine"));
        let mut theirs = base.to_vec();
        theirs[1].group = Some("grouped there".into());
        theirs[3].name = "renamed there".into();
        theirs.remove(2);
        theirs.push(repo("other"));

        let merged = super::merge_records(&base, &ours, &theirs, "path").unwrap();
        assert_eq!(
            names(&merged),
            ["renamed here", "renamed there", "mine", "other"]
        );
        assert_eq!(merged[0].group.as_deref(), Some("grouped there"));
    }
}
