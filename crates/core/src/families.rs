//! Which models use the same weights, and what each of them really takes on disk.
//!
//! A model is a list of files, and Ollama keeps a file once however many models use it. The size it
//! lists for a model counts all of them, so a model built from another looks as large as that one.
//! The API names the large files of a model but not their sizes; those follow from comparing models.
//! The small files, such as templates and licences, are left out: a few kB each.

use crate::{Error, Host, Model};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    sync::{
        Mutex, PoisonError,
        atomic::{AtomicUsize, Ordering},
    },
    thread,
};

/// How the models in one store hang together.
#[derive(Debug, Default)]
pub struct Map {
    /// Models with the same weights, the largest families first. Only those of two or more.
    pub families: Vec<Vec<Member>>,
    /// The models that share their weights with no other.
    pub alone: Vec<Member>,
    /// The models whose files are not known.
    pub unread: Vec<String>,
}

/// A model in a [`Map`].
#[derive(Debug, Clone, PartialEq)]
pub struct Member {
    /// Name with tag.
    pub name: String,
    /// The size Ollama lists.
    pub size: u64,
    /// What it adds to the models before it in the map, so that these add up to what is on disk.
    /// `None` if it cannot be told.
    pub adds: Option<u64>,
    /// What removing only this model gives back. `None` if it cannot be told.
    pub frees: Option<u64>,
    /// How many other models use a file of it.
    pub sharers: usize,
    /// How deep it is in its family: 0 for the model the others are shown under.
    pub depth: usize,
    /// Whether Ollama recorded that it was built from the model it is shown under.
    pub recorded: bool,
}

/// The large files a Modelfile from `/api/show` names, the weights first.
fn files(modelfile: &str) -> Vec<String> {
    let mut found = Vec::new();
    for line in modelfile.lines() {
        let Some((word, path)) = line.split_once(' ') else { continue };
        let digest = path.trim().rsplit(['/', '\\']).next().unwrap_or_default();
        let known = digest
            .strip_prefix("sha256-")
            .is_some_and(|hex| hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_hexdigit()));
        if matches!(word, "FROM" | "ADAPTER" | "DRAFT")
            && known
            && !found.iter().any(|f| f == digest)
        {
            found.push(digest.to_owned());
        }
    }
    found
}

/// Asks a host about each of its models and works out the map.
pub fn read(host: &Host) -> Result<Map, Error> {
    let models = host.snapshot()?.models;
    let next = AtomicUsize::new(0);
    let found = Mutex::new(HashMap::new());
    thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| {
                while let Some(model) = models.get(next.fetch_add(1, Ordering::Relaxed)) {
                    if let Ok(about) = host.describe(&model.name) {
                        let mut found = found.lock().unwrap_or_else(PoisonError::into_inner);
                        found.insert(model.name.clone(), files(&about.modelfile));
                    }
                }
            });
        }
    });
    Ok(map(&models, &found.into_inner().unwrap_or_else(PoisonError::into_inner)))
}

/// Works out the map from the files of each model, by name.
fn map(models: &[Model], files: &HashMap<String, Vec<String>>) -> Map {
    let mut unread = Vec::new();
    let mut by_weights: BTreeMap<&str, Vec<&Model>> = BTreeMap::new();
    let mut users: HashMap<&str, HashSet<&str>> = HashMap::new();
    for model in models {
        match files.get(&model.name).map(Vec::as_slice) {
            Some(parts @ [weights, ..]) => {
                by_weights.entry(weights).or_default().push(model);
                for part in parts {
                    users.entry(part).or_default().insert(&model.name);
                }
            }
            _ => unread.push(model.name.clone()),
        }
    }
    let sizes = sizes(models, files);

    let mut groups: Vec<_> = by_weights.into_values().map(|group| arrange(&group)).collect();
    groups.sort_by_key(|group| (std::cmp::Reverse(group.len()), group[0].0.name.to_lowercase()));

    let mut map = Map { unread, ..Map::default() };
    let mut seen: HashSet<&str> = HashSet::new();
    for group in groups {
        let members = group.into_iter().map(|(model, depth, recorded)| {
            let parts = &files[&model.name];
            let adds = rest(model.size, parts, &sizes, |part| seen.contains(part));
            let frees = rest(model.size, parts, &sizes, |part| users[part].len() > 1);
            let sharers: BTreeSet<_> =
                parts.iter().flat_map(|part| &users[part.as_str()]).collect();
            seen.extend(parts.iter().map(String::as_str));
            Member {
                name: model.name.clone(),
                size: model.size,
                adds,
                frees,
                sharers: sharers.len() - 1,
                depth,
                recorded,
            }
        });
        let mut members: Vec<_> = members.collect();
        if members.len() > 1 {
            map.families.push(members);
        } else {
            map.alone.append(&mut members);
        }
    }
    map
}

/// The sizes of the files that can be told: a model with one unknown file gives it away.
fn sizes<'a>(models: &[Model], files: &'a HashMap<String, Vec<String>>) -> HashMap<&'a str, u64> {
    let mut sizes: HashMap<&str, u64> = HashMap::new();
    loop {
        let before = sizes.len();
        for model in models {
            let Some(parts) = files.get(&model.name) else { continue };
            let mut unknown = parts.iter().filter(|part| !sizes.contains_key(part.as_str()));
            if let (Some(part), None) = (unknown.next(), unknown.next()) {
                let known: u64 = parts.iter().filter_map(|part| sizes.get(part.as_str())).sum();
                sizes.insert(part, model.size.saturating_sub(known));
            }
        }
        if sizes.len() == before {
            return sizes;
        }
    }
}

/// The size of a model without the files that are counted elsewhere.
fn rest(
    size: u64,
    parts: &[String],
    sizes: &HashMap<&str, u64>,
    elsewhere: impl Fn(&str) -> bool,
) -> Option<u64> {
    let (shared, own): (Vec<&str>, Vec<&str>) =
        parts.iter().map(String::as_str).partition(|part| elsewhere(part));
    let sum =
        |parts: &[&str]| parts.iter().map(|part| sizes.get(part).copied()).sum::<Option<u64>>();
    if shared.is_empty() {
        Some(size)
    } else {
        // Nothing of its own sums to 0.
        sum(&own).or_else(|| Some(size.saturating_sub(sum(&shared)?)))
    }
}

/// Puts a family in the order of a tree: each model with its depth, and whether its place in the
/// tree was recorded.
fn arrange<'a>(group: &[&'a Model]) -> Vec<(&'a Model, usize, bool)> {
    let parent = |model: &Model| {
        let name = &model.details.parent_model;
        let latest = format!("{name}:latest");
        group
            .iter()
            .position(|m| !name.is_empty() && (m.name == *name || m.name == latest))
            .filter(|&at| group[at].name != model.name)
    };
    let parents: Vec<_> = group.iter().map(|model| parent(model)).collect();
    // The likeliest origin: not built here as far as is known, then the most complete.
    let root = (0..group.len())
        .min_by_key(|&at| {
            let file = group[at].details.parent_model.starts_with("sha256-");
            let name = &group[at].name;
            (parents[at].is_some(), file, std::cmp::Reverse(group[at].size), name)
        })
        .unwrap_or_default();

    let mut order = Vec::new();
    let mut placed = vec![false; group.len()];
    let mut place = |start: usize, depth: usize, recorded: bool| {
        let mut stack = vec![(start, depth, recorded)];
        while let Some((at, depth, recorded)) = stack.pop() {
            if std::mem::replace(&mut placed[at], true) {
                continue;
            }
            order.push((group[at], depth, recorded));
            let children = (0..group.len()).rev().filter(|&child| parents[child] == Some(at));
            stack.extend(children.map(|child| (child, depth + 1, true)));
        }
    };
    place(root, 0, false);
    for at in (0..group.len()).filter(|&at| parents[at].is_none()) {
        place(at, 1, false);
    }
    // Names given away since can leave models that name each other.
    for at in 0..group.len() {
        place(at, 1, false);
    }
    order
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Models as name, size, parent and files.
    fn mapped(all: &[(&str, u64, &str, &[&str])]) -> Map {
        let models: Vec<Model> = all
            .iter()
            .map(|(name, size, parent, _)| {
                let details = serde_json::json!({ "parent_model": parent });
                let model = serde_json::json!({"name": name, "size": size, "details": details});
                serde_json::from_value(model).unwrap()
            })
            .collect();
        let files = all.iter().filter(|(.., files)| !files.is_empty()).map(|(name, .., files)| {
            ((*name).to_owned(), files.iter().map(|&file| file.to_owned()).collect())
        });
        map(&models, &files.collect())
    }

    /// Name, depth, recorded, adds and frees.
    type Brief<'a> = (&'a str, usize, bool, Option<u64>, Option<u64>);

    fn brief(members: &[Member]) -> Vec<Brief<'_>> {
        members.iter().map(|m| (m.name.as_str(), m.depth, m.recorded, m.adds, m.frees)).collect()
    }

    #[test]
    fn a_modelfile_names_its_files() {
        let hex = "0123456789abcdef".repeat(4);
        let text = format!(
            "# FROM a:latest\nFROM /m/blobs/sha256-{hex}\nDRAFT C:\\m\\sha256-{}\nFROM /m/sha256-12\n\
             TEMPLATE x\nFROM /m/blobs/sha256-{hex}",
            hex.replace('0', "f")
        );
        assert_eq!(
            files(&text),
            [format!("sha256-{hex}"), format!("sha256-{}", hex.replace('0', "f"))]
        );
        assert!(files("FROM x").is_empty());
    }

    #[test]
    fn a_model_built_from_another_adds_nothing() {
        let map = mapped(&[
            ("big:latest", 100, "base", &["w", "p"]),
            ("base:latest", 100, "", &["w", "p"]),
            ("bigger:latest", 100, "big", &["w", "p"]),
            ("other:latest", 70, "", &["x"]),
        ]);
        assert_eq!(
            brief(&map.families[0]),
            [
                ("base:latest", 0, false, Some(100), Some(0)),
                ("big:latest", 1, true, Some(0), Some(0)),
                ("bigger:latest", 2, true, Some(0), Some(0)),
            ]
        );
        assert_eq!(map.families[0][0].sharers, 2);
        assert_eq!(brief(&map.alone), [("other:latest", 0, false, Some(70), Some(70))]);
        assert_eq!(map.alone[0].sharers, 0);
    }

    #[test]
    fn the_part_only_one_model_has_is_told_apart() {
        // The text model has no projector, so removing the full one frees that.
        let map = mapped(&[
            ("full:27b", 110, "full:27b-q4", &["w", "p"]),
            ("text:latest", 100, "sha256-00", &["w"]),
        ]);
        assert_eq!(
            brief(&map.families[0]),
            [
                ("full:27b", 0, false, Some(110), Some(10)),
                ("text:latest", 1, false, Some(0), Some(0)),
            ]
        );
    }

    #[test]
    fn a_file_shared_between_families_is_counted_once() {
        let map = mapped(&[
            ("q3:latest", 60, "", &["w3", "p"]),
            ("q4:latest", 90, "", &["w4", "p"]),
            ("text:latest", 80, "", &["w4"]),
        ]);
        let all = map.families.iter().flatten().chain(&map.alone);
        assert_eq!(all.map(|m| m.adds.unwrap()).sum::<u64>(), 80 + 10 + 50);
        assert_eq!(brief(&map.alone), [("q3:latest", 0, false, Some(50), Some(50))]);
    }

    #[test]
    fn what_cannot_be_told_is_not_guessed() {
        let map = mapped(&[
            ("a:latest", 60, "", &["w", "x"]),
            ("b:latest", 70, "", &["w", "y"]),
            ("gone:latest", 5, "", &[]),
        ]);
        assert_eq!(
            brief(&map.families[0]),
            [("b:latest", 0, false, Some(70), None), ("a:latest", 1, false, None, None)]
        );
        assert_eq!(map.unread, ["gone:latest"]);
    }

    #[test]
    fn models_that_name_each_other_are_all_shown_once() {
        let map = mapped(&[("a:latest", 9, "b", &["w"]), ("b:latest", 9, "a", &["w"])]);
        assert_eq!(map.families[0].len(), 2);
    }
}
